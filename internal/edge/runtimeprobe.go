package edge

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
)

// reasoningControlRoute é a rota do llama-server que encerra o raciocínio de
// uma resposta em andamento. O edge só a anuncia (capabilities.reasoning_control)
// para um modelo cujo runtime a traz.
const reasoningControlRoute = "/v1/chat/completions/control"

// maxProbeBytes limita quanto de cada arquivo do runtime é lido na sondagem.
// Os módulos do llama-server pesam cerca de 10 MiB; o teto só protege de um
// caminho do manifesto que aponte para outra coisa.
const maxProbeBytes = 128 << 20

// runtimeHasReasoningControl diz se o runtime cujo llama-server.exe fica em
// artifactPath registra a rota de controle. A resposta vem dos bytes, sem
// executar nada: o texto da rota fica no próprio llama-server.exe (builds
// antigos) ou no llama-server-impl.dll ao lado dele (builds novos).
//
// Falha fechada: caminho vazio, arquivo ilegível ou rota ausente dão false.
// Não depende da versão do build, porque um fork pode ter a rota antes ou
// depois do upstream com o mesmo número.
func runtimeHasReasoningControl(artifactPath string) bool {
	artifactPath = strings.TrimSpace(artifactPath)
	if artifactPath == "" {
		return false
	}
	candidates := []string{artifactPath}
	if siblings, err := filepath.Glob(filepath.Join(filepath.Dir(artifactPath), "llama-server*.dll")); err == nil {
		candidates = append(candidates, siblings...)
	}
	for _, candidate := range candidates {
		if fileContains(candidate, []byte(reasoningControlRoute)) {
			return true
		}
	}
	return false
}

// fileContains procura needle nos bytes de um arquivo comum, em blocos, sem
// carregá-lo inteiro na memória.
func fileContains(path string, needle []byte) bool {
	info, err := os.Stat(path)
	if err != nil || !info.Mode().IsRegular() {
		return false
	}
	file, err := os.Open(path)
	if err != nil {
		return false
	}
	defer file.Close()

	const block = 1 << 20
	buffer := make([]byte, block+len(needle))
	carry := 0
	var total int64
	for total < maxProbeBytes {
		read, readErr := file.Read(buffer[carry : carry+block])
		if read > 0 {
			total += int64(read)
			window := buffer[:carry+read]
			if bytes.Contains(window, needle) {
				return true
			}
			// Mantém o fim do bloco: o texto pode cruzar a divisa.
			keep := len(needle) - 1
			if keep > len(window) {
				keep = len(window)
			}
			copy(buffer, window[len(window)-keep:])
			carry = keep
		}
		if readErr != nil {
			return false
		}
	}
	return false
}
