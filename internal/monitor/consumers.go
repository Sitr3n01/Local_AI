package monitor

import (
	"sort"
	"strings"
	"time"
)

const (
	// consumerInterval is how often every process's memory is read.
	consumerInterval = 5 * time.Second
	// consumerLimit is how many programs the snapshot names.
	consumerLimit = 6
)

type processMemoryReading struct {
	workingSet float64
	private    float64
}

// topMemoryConsumers groups the readings by image name and keeps the programs
// holding the most physical memory. The working set is what competes with a
// model for RAM; the private bytes are what it charges against commit.
func topMemoryConsumers(table map[uint32]procEntry, readings map[uint32]processMemoryReading, limit int) []memoryConsumer {
	grouped := make(map[string]*memoryConsumer)
	for pid, reading := range readings {
		name := strings.TrimSpace(table[pid].Exe)
		if name == "" {
			continue
		}
		key := strings.ToLower(name)
		entry := grouped[key]
		if entry == nil {
			entry = &memoryConsumer{Name: name}
			grouped[key] = entry
		}
		entry.Count++
		entry.WorkingSetBytes += reading.workingSet
		entry.PrivateBytes += reading.private
	}
	list := make([]memoryConsumer, 0, len(grouped))
	for _, entry := range grouped {
		list = append(list, *entry)
	}
	sort.Slice(list, func(i, j int) bool {
		if list[i].WorkingSetBytes != list[j].WorkingSetBytes {
			return list[i].WorkingSetBytes > list[j].WorkingSetBytes
		}
		return list[i].Name < list[j].Name
	})
	if len(list) > limit {
		list = list[:limit]
	}
	return list
}
