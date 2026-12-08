//! Segurança do pipe de concessões: só o usuário dono do processo consegue abrir o pipe.
//!
//! O descritor é montado a partir de SDDL com o SID do usuário do processo, com uma DACL
//! protegida (sem herança) e um único acesso permitido:
//!
//! ```text
//! D:P(A;;GRGW;;;<SID do usuário>)
//! ```
//!
//! `GR` e `GW` são `GENERIC_READ` e `GENERIC_WRITE`. Em pipes, `GENERIC_WRITE` inclui
//! `FILE_APPEND_DATA`, que é o mesmo bit de `FILE_CREATE_PIPE_INSTANCE`; por isso o próprio
//! usuário também consegue criar as instâncias seguintes do pipe.

use std::ffi::c_void;
use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Descritor de segurança do pipe: dono da memória devolvida pelo Windows, liberada no `Drop`.
pub(crate) struct PipeSecurity {
    descriptor: PSECURITY_DESCRIPTOR,
    // Em `Box` para o ponteiro entregue ao Windows continuar estável se esta struct mudar de lugar.
    attributes: Box<SECURITY_ATTRIBUTES>,
}

// SAFETY: o descritor é criado uma vez, nunca é alterado depois e só é lido (pelo Windows, em
// `CreateNamedPipe`); então pode ser compartilhado e movido entre threads.
unsafe impl Send for PipeSecurity {}
unsafe impl Sync for PipeSecurity {}

impl PipeSecurity {
    /// Monta o descritor do usuário atual. Falha fechada: o chamador não deve criar o pipe sem ele.
    pub(crate) fn current_user_only() -> io::Result<Self> {
        let sid = current_user_sid()?;
        Self::from_sddl(&format!("D:P(A;;GRGW;;;{sid})"))
    }

    fn from_sddl(sddl: &str) -> io::Result<Self> {
        let wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `wide` termina em zero e vive durante a chamada; `descriptor` é uma saída válida.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if ok == 0 || descriptor.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            descriptor,
            attributes: Box::new(SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            }),
        })
    }

    /// Ponteiro para o `SECURITY_ATTRIBUTES`, no formato que o tokio pede.
    ///
    /// Vale enquanto `self` existir: quem o usa precisa de `&self` durante a chamada.
    pub(crate) fn as_raw(&self) -> *mut c_void {
        ptr::from_ref::<SECURITY_ATTRIBUTES>(&self.attributes)
            .cast_mut()
            .cast()
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        // SAFETY: `descriptor` veio de `ConvertStringSecurityDescriptorToSecurityDescriptorW`
        // (que exige `LocalFree`) e é liberado uma única vez, aqui.
        unsafe {
            LocalFree(self.descriptor);
        }
    }
}

/// Fecha o `HANDLE` ao sair do escopo.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: o handle veio de `OpenProcessToken` e é fechado uma única vez.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// O SID do usuário do processo, em texto (`S-1-5-21-...`).
pub(crate) fn current_user_sid() -> io::Result<String> {
    let mut raw: HANDLE = ptr::null_mut();
    // SAFETY: `GetCurrentProcess` devolve um pseudo-handle válido; `raw` é uma saída válida.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedHandle(raw);

    let mut needed = 0u32;
    // SAFETY: a primeira chamada, com buffer nulo, só pergunta o tamanho (falha esperada).
    unsafe {
        GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    // `u64` garante o alinhamento que `TOKEN_USER` exige.
    let mut buf = vec![0u64; (needed as usize).div_ceil(size_of::<u64>())];
    // SAFETY: `buf` tem pelo menos `needed` bytes.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a chamada acima preencheu `buf` com um `TOKEN_USER`, alinhado e vivo até o fim da função.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };

    sid_to_string(sid)
}

/// Texto de um SID. `sid` precisa apontar para um SID válido.
fn sid_to_string(sid: PSID) -> io::Result<String> {
    let mut wide: *mut u16 = ptr::null_mut();
    // SAFETY: `sid` é um SID válido (garantido por quem chama); `wide` é uma saída válida.
    if unsafe { ConvertSidToStringSidW(sid, &mut wide) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `wide` aponta para um texto UTF-16 terminado em zero, alocado pelo Windows, e é
    // liberado com `LocalFree` logo depois de copiado.
    let text = unsafe {
        let mut len = 0;
        while *wide.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16(std::slice::from_raw_parts(wide, len));
        LocalFree(wide.cast());
        text
    };
    text.map_err(|_| io::Error::other("SID inválido"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, GetAce, GetSecurityDescriptorControl,
        PSID, SE_DACL_PROTECTED,
    };

    /// A DACL de um objeto do kernel, lida de volta do handle.
    #[derive(Debug)]
    pub(crate) struct ReadDacl {
        /// Tipo e SID de cada ACE (`0` = acesso permitido).
        pub aces: Vec<(u8, String)>,
        /// A DACL não herda ACEs do pai.
        pub protected: bool,
    }

    /// Lê com `GetSecurityInfo` a DACL do objeto em `handle`.
    pub(crate) fn read_dacl(handle: HANDLE) -> io::Result<ReadDacl> {
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `handle` é um handle válido com READ_CONTROL (o criador do pipe o tem) e as
        // saídas são ponteiros válidos; o descritor devolvido é liberado abaixo.
        let status = unsafe {
            GetSecurityInfo(
                handle,
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut dacl,
                ptr::null_mut(),
                &mut descriptor,
            )
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let result = (|| {
            if dacl.is_null() {
                return Err(io::Error::other("objeto sem DACL (acesso total a todos)"));
            }
            let mut control = 0u16;
            let mut revision = 0u32;
            // SAFETY: `descriptor` é válido e as saídas também.
            if unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) } == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `dacl` aponta para uma ACL válida dentro de `descriptor`.
            let count = u32::from(unsafe { (*dacl).AceCount });
            let mut aces = Vec::new();
            for i in 0..count {
                let mut ace: *mut c_void = ptr::null_mut();
                // SAFETY: `i` < número de ACEs; `ace` é uma saída válida.
                if unsafe { GetAce(dacl, i, &mut ace) } == 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: todo ACE começa com `ACE_HEADER`; no tipo 0 (permitido) o SID começa
                // em `SidStart`.
                let (kind, sid) = unsafe {
                    let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
                    ((*ace).Header.AceType, ptr::addr_of_mut!((*ace).SidStart))
                };
                aces.push((kind, sid_to_string(sid.cast::<c_void>() as PSID)?));
            }
            Ok(ReadDacl {
                aces,
                protected: control & SE_DACL_PROTECTED != 0,
            })
        })();
        // SAFETY: o descritor de `GetSecurityInfo` é alocado pelo Windows e liberado com `LocalFree`.
        unsafe {
            LocalFree(descriptor);
        }
        result
    }

    #[test]
    fn user_sid_looks_like_a_sid() {
        let sid = current_user_sid().unwrap();
        assert!(sid.starts_with("S-1-5-"), "{sid}");
    }

    #[test]
    fn descriptor_builds_and_frees() {
        let security = PipeSecurity::current_user_only().unwrap();
        assert!(!security.as_raw().is_null());
        // um SDDL inválido falha em vez de cair no padrão
        assert!(PipeSecurity::from_sddl("isto não é sddl").is_err());
    }
}
