package monitor

import "testing"

const (
	discrete   = "luid_0x00000000_0x00018459_phys_0"
	integrated = "luid_0x00000000_0x0000D4F2_phys_0"
)

func TestChooseAdapterPrefersTheEdgesChoice(t *testing.T) {
	dedicated := map[string]float64{discrete: 4 << 30, integrated: 512 << 20}
	if got := chooseAdapter(dedicated, integrated); got != integrated {
		t.Fatalf("chooseAdapter kept %q, want the edge's %q", got, integrated)
	}
}

func TestChooseAdapterFallsBackToTheBusiestAdapter(t *testing.T) {
	dedicated := map[string]float64{discrete: 4 << 30, integrated: 512 << 20, "not-an-adapter": 64 << 30}
	if got := chooseAdapter(dedicated, "luid_0x00000000_0x0000FFFF_phys_0"); got != discrete {
		t.Fatalf("chooseAdapter = %q, want the busiest real adapter %q", got, discrete)
	}
}

// The tie-break is the edge's: the lexically smaller instance wins, so both
// processes land on the same adapter when nothing separates them.
func TestChooseAdapterBreaksTiesTheSameWayEveryTime(t *testing.T) {
	dedicated := map[string]float64{discrete: 0, integrated: 0}
	for attempt := 0; attempt < 50; attempt++ {
		if got := chooseAdapter(dedicated, ""); got != integrated {
			t.Fatalf("attempt %d chose %q; an idle host must not alternate", attempt, got)
		}
	}
	if got := chooseAdapter(nil, ""); got != "" {
		t.Fatalf("no adapters chose %q", got)
	}
}

func TestAdapterUtilizationIsTheBusiestEngineSummedAcrossProcesses(t *testing.T) {
	engines := map[string]float64{
		"pid_100_" + discrete + "_eng_0_engtype_3D":          7,
		"pid_200_" + discrete + "_eng_0_engtype_3D":          5,
		"pid_300_" + discrete + "_eng_3_engtype_Compute_0":   61,
		"pid_300_" + discrete + "_eng_4_engtype_Compute_1":   20,
		"pid_100_" + integrated + "_eng_0_engtype_3D":        99,
		"pid_400_" + discrete + "_eng_5_engtype_VideoDecode": 0,
	}
	got := adapterUtilization(engines, discrete)
	if got == nil || *got != 61 {
		t.Fatalf("utilization = %v, want 61: the compute engine, not an average and not the other adapter", got)
	}
}

func TestAdapterUtilizationClampsAndReportsAbsence(t *testing.T) {
	engines := map[string]float64{
		"pid_1_" + discrete + "_eng_0_engtype_3D": 70,
		"pid_2_" + discrete + "_eng_0_engtype_3D": 45,
	}
	if got := adapterUtilization(engines, discrete); got == nil || *got != 100 {
		t.Fatalf("utilization = %v, want the sum clamped to 100", got)
	}
	if got := adapterUtilization(engines, integrated); got != nil {
		t.Fatalf("an adapter with no engine readings reported %v, want nil", *got)
	}
	if got := adapterUtilization(nil, ""); got != nil {
		t.Fatalf("no adapter reported %v", *got)
	}
}

func TestProcessGPUMiBReadsOneProcessOnOneAdapter(t *testing.T) {
	processes := map[string]float64{
		"pid_4242_" + discrete:   12 << 30,
		"pid_4242_" + integrated: 64 << 20,
		"pid_77_" + discrete:     1 << 30,
	}
	got := processGPUMiB(processes, 4242, discrete)
	if got == nil || *got != 12*1024 {
		t.Fatalf("process VRAM = %v MiB, want 12288", got)
	}
	if got := processGPUMiB(processes, 9, discrete); got != nil {
		t.Fatalf("an absent process reported %v", *got)
	}
}

func TestParseAdapterLUIDReadsHighPartFirst(t *testing.T) {
	high, low, ok := parseAdapterLUID("luid_0x00000001_0x00018459_phys_0")
	if !ok || high != 1 || low != 0x18459 {
		t.Fatalf("parseAdapterLUID = %#x %#x %v", high, low, ok)
	}
	for _, bad := range []string{"", "luid_0x1_0x2_phys_0", "pid_1_luid_0x00000000_0x00018459_phys_0", "luid_0x00000000_0x00018459"} {
		if _, _, ok := parseAdapterLUID(bad); ok {
			t.Errorf("parseAdapterLUID(%q) accepted a malformed instance", bad)
		}
	}
}

func TestProcessSharedChangeRequiresTheSameIdleServer(t *testing.T) {
	idle := activity{Phase: phaseReady, Model: "a"}
	busy := activity{Phase: phasePrompt, Model: "a"}
	process := processSample{PID: 42, Count: 1, VRAMSharedMiB: ptr(148)}
	s := hardwareSample{GPUAdapter: "gpu0", ModelProcess: &process, VRAMSharedMiB: ptr(900)}
	var baseline idleProcessMemory
	check := func(a activity, want *float64) {
		t.Helper()
		baseline.observe(a, &s)
		got := s.ModelProcess.SharedDeltaMiB
		if (got == nil) != (want == nil) || got != nil && *got != *want {
			t.Fatalf("%s shared change %v, want %v", a.Phase, got, want)
		}
	}
	check(busy, nil)
	check(idle, nil)
	s.ModelProcess.VRAMSharedMiB = ptr(384)
	check(busy, ptr(236))
	check(activity{Phase: phaseGenerating, Model: "a"}, ptr(236))
	check(idle, nil)
	s.ModelProcess.VRAMSharedMiB = ptr(300)
	check(activity{Phase: phaseWorking, Model: "a"}, ptr(-84))
	check(activity{Phase: phaseLoading, Model: "a"}, nil)
	check(busy, nil)
	for _, change := range []func(){
		func() { s.GPUAdapter = "gpu1" },
		func() { s.ModelProcess.PID++ },
		func() { s.ModelProcess.Count = 2 },
		func() { s.ModelProcess.VRAMSharedMiB = nil },
		func() { busy.Model = "b" },
		func() { busy.Progress = &loadProgress{} },
	} {
		check(idle, nil)
		change()
		check(busy, nil)
		s.GPUAdapter = "gpu0"
		s.ModelProcess = &process
		busy = activity{Phase: phasePrompt, Model: "a"}
		check(busy, nil)
	}
	check(idle, nil)
	s.ModelProcess = nil
	baseline.observe(busy, &s)
	s.ModelProcess = &process
	check(busy, nil)
	if process.SharedDeltaMiB != nil || *process.VRAMSharedMiB != 148 {
		t.Fatal("sampler memory was modified")
	}
}
