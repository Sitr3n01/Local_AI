package edge

import (
	"context"
	"strings"
	"testing"
	"time"
)

// The live VRAM check (liveVRAMVerdict), on the numbers of the reference
// workstation (2026-12-03): the whole adapter starts paging into shared memory
// at ~12.7 GiB, and the desktop holds 3.5 to 5.5 GiB before a model loads.

func vramModel(id string, peak float64) Model {
	usable := 12990.0 / 1024
	return Model{ID: id, PeakVRAMGiB: &peak, UsableVRAMGiB: &usable}
}

func adapter(mib float64) gpuMemorySnapshot {
	return gpuMemorySnapshot{DedicatedMiB: mib, SharedMiB: 400}
}

func TestLiveVRAMVerdict(t *testing.T) {
	gemma32k := vramModel("gemma-32k", 7.16)
	gemma256k := vramModel("gemma-256k", 9.67)
	open := capacityStatus{Available: true, Reason: "commit_headroom_available"}

	t.Run("a model that fits beside the desktop is admitted", func(t *testing.T) {
		got := liveVRAMVerdict(open, gemma256k, nil, nil, nil, adapter(3500), nil)
		if !got.Available || got.FreeVRAMGiB == nil || *got.FreeVRAMGiB != 9.27 {
			t.Fatalf("verdict = %+v", got)
		}
	})
	t.Run("a model that would page is refused with the numbers", func(t *testing.T) {
		got := liveVRAMVerdict(open, gemma256k, nil, nil, nil, adapter(5632), nil)
		if got.Available || got.Reason != "insufficient_vram_now" {
			t.Fatalf("verdict = %+v", got)
		}
		if *got.PeakVRAMGiB != 9.67 || *got.AdapterVRAMGiB != 5.5 || *got.FreeVRAMGiB != 7.19 || *got.UsableVRAMGiB != 12.69 {
			t.Fatalf("numbers = peak %v adapter %v free %v usable %v", *got.PeakVRAMGiB, *got.AdapterVRAMGiB, *got.FreeVRAMGiB, *got.UsableVRAMGiB)
		}
	})
	t.Run("half a gibibyte over is still admitted", func(t *testing.T) {
		over := vramModel("over", 7.6) // free 7.19: 0.41 GiB short
		if got := liveVRAMVerdict(open, over, nil, nil, nil, adapter(5632), nil); !got.Available {
			t.Fatalf("verdict = %+v", got)
		}
	})
	t.Run("the model a swap unloads is credited", func(t *testing.T) {
		loaded := vramModel("loaded", 8.0)
		running := map[string]string{"loaded": "ready"}
		// The adapter holds the desktop (3.5 GiB) and the loaded model (8.0).
		got := liveVRAMVerdict(open, gemma256k, []Model{loaded, gemma256k}, running, nil, adapter(3584+8192), nil)
		if !got.Available || got.ReclaimableVRAMGiB == nil || *got.ReclaimableVRAMGiB != 8 {
			t.Fatalf("verdict = %+v", got)
		}
	})
	t.Run("a running model, another refusal, a missing ceiling or reading leave the verdict alone", func(t *testing.T) {
		running := open
		running.ModelRunning = true
		if got := liveVRAMVerdict(running, gemma256k, nil, nil, nil, adapter(15000), nil); !got.Available {
			t.Fatalf("running model refused: %+v", got)
		}
		refused := capacityStatus{Available: false, Reason: "insufficient_physical_memory"}
		if got := liveVRAMVerdict(refused, gemma256k, nil, nil, nil, adapter(15000), nil); got.Reason != "insufficient_physical_memory" {
			t.Fatalf("other refusal replaced: %+v", got)
		}
		noCeiling := gemma256k
		noCeiling.UsableVRAMGiB = nil
		if got := liveVRAMVerdict(open, noCeiling, nil, nil, nil, adapter(15000), nil); !got.Available {
			t.Fatalf("model without a ceiling refused: %+v", got)
		}
		if got := liveVRAMVerdict(open, gemma32k, nil, nil, nil, gpuMemorySnapshot{}, errGPUMemoryUnavailable); !got.Available {
			t.Fatalf("unreadable adapter refused: %+v", got)
		}
	})
}

func TestLiveVRAMRefusalSaysWhatToClose(t *testing.T) {
	open := capacityStatus{Available: true, Model: "gemma4-12b-qat-ud-q4xl-256k", Tier: "256k"}
	got := liveVRAMVerdict(open, vramModel("gemma", 9.67), nil, nil, nil, adapter(5632), nil)
	text := capacityRefusal(got, nil)
	for _, want := range []string{
		"Não há VRAM livre para o modelo gemma4-12b-qat-ud-q4xl-256k no contexto de 256k agora",
		"precisa de 9,7 GiB e há 7,2 GiB livres",
		"o resto da máquina já ocupa 5,5 GiB",
		"Faltam 2,5 GiB",
		"Feche programas que usam a GPU",
	} {
		if !strings.Contains(text, want) {
			t.Errorf("refusal lacks %q:\n%s", want, text)
		}
	}
}

func tieredVRAMModel() Model {
	usable, budget := 12990.0/1024, 15.92
	commit, ram := 6.0, 9.5
	tier := func(name string, tokens int, vram float64, experimental bool) Tier {
		v := vram
		return Tier{Name: name, Key: "qwen4--" + name, Tokens: tokens, Experimental: experimental,
			PeakVRAMGiB: &v, PeakCommitGiB: &commit, PeakRAMGiB: &ram, OffloadsTensors: true}
	}
	top := 8.2
	return Model{
		ID: "qwen4", PeakVRAMGiB: &top, PeakCommitGiB: &commit, PeakRAMGiB: &ram, OffloadsTensors: true,
		UsableVRAMGiB: &usable, DeviceVRAMGiB: &budget,
		Tiers: []Tier{
			tier("32k", 32768, 4.36, false),
			tier("128k", 131072, 5.1, false),
			tier("256k", 262144, 6.15, false),
			tier("512k", 524288, 8.2, false),
			tier("1024k", 1048576, 12.2, true),
		},
	}
}

func TestLiveFittingTierIsTheLargestThatFitsNow(t *testing.T) {
	model := tieredVRAMModel()
	server := &Server{cfg: Config{Models: []Model{model}, VRAMAdmission: true}}

	fit := func(mib float64) (Tier, bool) {
		choice := server.controlChoice(model, admissionSample{memory: memorySnapshot{CommitGiB: 40, PhysicalGiB: 20}, gpu: adapter(mib)})
		return choice.tier, choice.capacity.Available
	}
	// Desktop at 5.5 GiB: 7.19 free (+0.5 slack) holds the 256k tier, not the 512k.
	tier, ok := fit(5632)
	if !ok || tier.Name != "256k" {
		t.Fatalf("fitting tier = %q, %v; want 256k", tier.Name, ok)
	}
	// A quiet desktop fits the ceiling; the experimental 1M is never chosen.
	if tier, ok := fit(600); !ok || tier.Name != "512k" {
		t.Fatalf("fitting tier = %q, %v; want 512k", tier.Name, ok)
	}
	// A full card fits nothing.
	if tier, ok := fit(12000); ok {
		t.Fatalf("fitting tier = %q on a full card", tier.Name)
	}
}

func TestStatusReportsTheTierThatFitsNow(t *testing.T) {
	model := tieredVRAMModel()
	server := &Server{cfg: Config{Models: []Model{model}, VRAMAdmission: true}}
	memory := memorySnapshot{CommitGiB: 40, PhysicalGiB: 20}

	got := server.controlChoice(model, admissionSample{memory: memory, gpu: adapter(5632)}).capacity
	if !got.Available || got.Tier != "256k" {
		t.Fatalf("status capacity = %+v; want available at 256k", got)
	}
	got = server.controlChoice(model, admissionSample{memory: memory, gpu: adapter(12000)}).capacity
	if got.Available || got.Reason != "insufficient_vram_now" {
		t.Fatalf("status capacity = %+v; want the ceiling's refusal", got)
	}
	server.cfg.VRAMAdmission = false
	if got := server.controlChoice(model, admissionSample{memory: memory, gpu: adapter(12000)}).capacity; !got.Available {
		t.Fatalf("CIA_EDGE_VRAM_ADMISSION=off still refused: %+v", got)
	}
}

func TestAfterUnloadTheVRAMIsReadAgainUntilTheDriverReleasesIt(t *testing.T) {
	backend, _ := runningBackend(t, `{"running":[]}`)
	cfg := testConfig(backend.URL)
	peak, usable := 9.67, 12990.0/1024
	commit := 8.0
	cfg.Models[0].PeakVRAMGiB = &peak
	cfg.Models[0].UsableVRAMGiB = &usable
	cfg.Models[0].PeakCommitGiB = &commit
	server, err := New(cfg)
	if err != nil {
		t.Fatal(err)
	}
	server.memoryStatus = fixedMemory(60, 40)
	defer func(reads int, interval time.Duration) {
		afterUnloadVRAMReads, afterUnloadVRAMInterval = reads, interval
	}(afterUnloadVRAMReads, afterUnloadVRAMInterval)
	afterUnloadVRAMInterval = time.Millisecond

	// The first two readings still show the outgoing model; the third does not.
	readings := []float64{11800, 11800, 3584}
	calls := 0
	server.gpuMemory = func() (gpuMemorySnapshot, error) {
		reading := readings[min(calls, len(readings)-1)]
		calls++
		return adapter(reading), nil
	}
	got, err := server.chooseAfterUnload(context.Background(), server.cfg.Models[0], nil)
	if err != nil {
		t.Fatal(err)
	}
	if !got.capacity.Available || calls != 3 {
		t.Fatalf("verdict = %+v after %d readings; want admitted on the third", got, calls)
	}

	// A card that stays full is refused once the readings run out.
	calls = 0
	readings = []float64{11800}
	got, _ = server.chooseAfterUnload(context.Background(), server.cfg.Models[0], nil)
	if got.capacity.Available || got.capacity.Reason != "insufficient_vram_now" || calls != afterUnloadVRAMReads {
		t.Fatalf("verdict = %+v after %d readings", got, calls)
	}
}

// The live check is on by default and turns off without a new deployment.
func TestVRAMAdmissionSwitch(t *testing.T) {
	if !DefaultConfig().VRAMAdmission {
		t.Fatal("the live VRAM check is off by default")
	}
	// Placeholder credentials: ConfigFromEnv validates them before it returns.
	for i, name := range []string{"CIA_INFERENCE_TOKEN", "CIA_ADMIN_TOKEN", "CIA_ROUTER_TOKEN", "CIA_CLAUDE_GATEWAY_TOKEN"} {
		t.Setenv(name, strings.Repeat(string(rune('a'+i)), 40))
	}
	t.Setenv("CIA_EDGE_VRAM_ADMISSION", "off")
	cfg, err := ConfigFromEnv()
	if err != nil {
		t.Fatal(err)
	}
	if cfg.VRAMAdmission {
		t.Fatal("CIA_EDGE_VRAM_ADMISSION=off left the check on")
	}
	t.Setenv("CIA_EDGE_VRAM_ADMISSION", "talvez")
	if _, err := ConfigFromEnv(); err == nil {
		t.Fatal("an invalid CIA_EDGE_VRAM_ADMISSION was accepted")
	}
}
