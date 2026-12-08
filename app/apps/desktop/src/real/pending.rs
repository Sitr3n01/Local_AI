//! Respostas da interface que chegam depois da pergunta: um `oneshot` por id de pedido.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::oneshot;

/// Pedidos esperando resposta da interface, por id.
pub struct Pending<T> {
    map: Mutex<HashMap<String, oneshot::Sender<T>>>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self {
            map: Mutex::new(HashMap::new()),
        }
    }
}

impl<T> Pending<T> {
    /// Registra um pedido. Descartar o [`Waiter`] (resposta, prazo ou cancelamento) o remove.
    pub fn register(self: &Arc<Self>, id: String) -> Waiter<T> {
        let (tx, rx) = oneshot::channel();
        self.lock().insert(id.clone(), tx);
        Waiter {
            rx,
            id,
            owner: Arc::clone(self),
        }
    }

    /// Entrega a resposta. `false` se o pedido não existe mais (expirou ou foi cancelado).
    pub fn resolve(&self, id: &str, value: T) -> bool {
        match self.lock().remove(id) {
            Some(tx) => tx.send(value).is_ok(),
            None => false,
        }
    }

    /// Quantos pedidos esperam resposta.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, oneshot::Sender<T>>> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A espera por uma resposta.
pub struct Waiter<T> {
    rx: oneshot::Receiver<T>,
    id: String,
    owner: Arc<Pending<T>>,
}

impl<T> Waiter<T> {
    /// A resposta, ou `None` se o prazo passou ou o pedido foi descartado.
    pub async fn wait(mut self, timeout: Duration) -> Option<T> {
        tokio::time::timeout(timeout, &mut self.rx)
            .await
            .ok()
            .and_then(Result::ok)
    }
}

impl<T> Drop for Waiter<T> {
    fn drop(&mut self) {
        self.owner.lock().remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answer_reaches_the_waiter_and_cleans_up() {
        let pending = Arc::new(Pending::<u8>::default());
        let waiter = pending.register("a".into());
        assert!(pending.resolve("a", 7));
        assert_eq!(waiter.wait(Duration::from_secs(1)).await, Some(7));
        assert_eq!(pending.len(), 0);
        assert!(!pending.resolve("a", 8), "já foi respondido");
    }

    #[tokio::test(start_paused = true)]
    async fn timeout_and_drop_remove_the_entry() {
        let pending = Arc::new(Pending::<u8>::default());
        let waiter = pending.register("a".into());
        assert_eq!(waiter.wait(Duration::from_secs(5)).await, None);
        assert_eq!(pending.len(), 0);
        let waiter = pending.register("b".into());
        drop(waiter);
        assert!(!pending.resolve("b", 1));
    }
}
