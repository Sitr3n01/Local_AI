//go:build windows

package main

import (
	"context"
	"errors"
	"fmt"
	"runtime"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

// The server is the router and the edge, each run by its own scheduled task
// through cia-supervisor (ADR 0004). The tasks have no trigger of their own:
// the tray starts them when it opens and ends them on "Encerrar", so the one
// startup entry Task Manager shows decides whether IA Local runs at logon.

var (
	ole32    = windows.NewLazySystemDLL("ole32.dll")
	oleaut32 = windows.NewLazySystemDLL("oleaut32.dll")

	procCoCreateInstance = ole32.NewProc("CoCreateInstance")
	procSysAllocString   = oleaut32.NewProc("SysAllocString")
	procSysFreeString    = oleaut32.NewProc("SysFreeString")

	clsidTaskScheduler = windows.GUID{Data1: 0x0F87369F, Data2: 0xA4E5, Data3: 0x4CFC, Data4: [8]byte{0xBD, 0x3E, 0x73, 0xE6, 0x15, 0x45, 0x72, 0xDD}}
	iidTaskService     = windows.GUID{Data1: 0x2FABA4C7, Data2: 0x4DA9, Data3: 0x4013, Data4: [8]byte{0x96, 0x97, 0x20, 0xCC, 0x3F, 0xD4, 0x0F, 0x85}}
)

const (
	clsctxInprocServer = 1
	sFalse             = syscall.Errno(1)

	// Vtable slots after IUnknown (0-2) and IDispatch (3-6), from taskschd.h.
	serviceGetFolder = 7
	serviceConnect   = 10
	folderGetTask    = 13
	taskGetState     = 9
	taskRun          = 12

	taskStateQueued  = 2
	taskStateRunning = 4

	// monitorSettle is how long a freshly started monitor is watched: one
	// that is still running after it serves the page; one that exits with an
	// error failed to start.
)

// comObject is a COM interface pointer; its first word is the vtable.
type comObject struct {
	vtbl *[32]uintptr
}

func (o *comObject) call(slot int, args ...uintptr) error {
	result, _, _ := syscall.SyscallN(o.vtbl[slot], append([]uintptr{uintptr(unsafe.Pointer(o))}, args...)...)
	if int32(result) < 0 {
		return syscall.Errno(uint32(result))
	}
	return nil
}

func (o *comObject) release() {
	if o != nil {
		_, _, _ = syscall.SyscallN(o.vtbl[2], uintptr(unsafe.Pointer(o)))
	}
}

// variant is an empty VARIANT; the ABI passes it by reference.
type variant struct {
	vt       uint16
	reserved [3]uint16
	value    [2]uintptr
}

func allocBSTR(value string) (uintptr, error) {
	encoded, err := windows.UTF16PtrFromString(value)
	if err != nil {
		return 0, err
	}
	bstr, _, _ := procSysAllocString.Call(uintptr(unsafe.Pointer(encoded)))
	if bstr == 0 {
		return 0, errors.New("allocate BSTR")
	}
	return bstr, nil
}

type windowsServerControl struct {
	tasks []string // start order: router, then edge
}

func newServerControl(environment string) (serverControl, error) {
	var title string
	switch environment {
	case "canary":
		title = "Canary"
	case "final":
		title = "Final"
	default:
		return nil, fmt.Errorf("ambiente desconhecido: %q", environment)
	}
	prefix := "CIA Local AI v2 " + title + " "
	return &windowsServerControl{tasks: []string{prefix + "Router", prefix + "Edge"}}, nil
}

// Start runs each task that is not already running or queued.
func (s *windowsServerControl) Start(context.Context) error {
	return withTasks(s.tasks, func(name string, task *comObject) error {
		state, err := taskState(task)
		if err != nil {
			return fmt.Errorf("ler o estado da tarefa %q: %w", name, err)
		}
		if state == taskStateRunning || state == taskStateQueued {
			return nil
		}
		var params variant
		var running *comObject
		if err := task.call(taskRun, uintptr(unsafe.Pointer(&params)), uintptr(unsafe.Pointer(&running))); err != nil {
			return fmt.Errorf("iniciar a tarefa %q: %w", name, err)
		}
		running.release()
		return nil
	})
}

func taskState(task *comObject) (int32, error) {
	var state int32
	err := task.call(taskGetState, uintptr(unsafe.Pointer(&state)))
	return state, err
}

// withTasks connects to the Task Scheduler on a COM-initialised thread and
// hands each named task in the root folder to use, in order.
func withTasks(names []string, use func(string, *comObject) error) error {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if err := windows.CoInitializeEx(0, windows.COINIT_MULTITHREADED); err != nil && !errors.Is(err, sFalse) {
		return fmt.Errorf("inicializar COM: %w", err)
	}
	defer windows.CoUninitialize()

	var service *comObject
	if result, _, _ := procCoCreateInstance.Call(uintptr(unsafe.Pointer(&clsidTaskScheduler)), 0, clsctxInprocServer,
		uintptr(unsafe.Pointer(&iidTaskService)), uintptr(unsafe.Pointer(&service))); int32(result) < 0 || service == nil {
		return fmt.Errorf("abrir o Agendador de Tarefas: %w", syscall.Errno(uint32(result)))
	}
	defer service.release()
	var server, user, domain, password variant
	if err := service.call(serviceConnect, uintptr(unsafe.Pointer(&server)), uintptr(unsafe.Pointer(&user)),
		uintptr(unsafe.Pointer(&domain)), uintptr(unsafe.Pointer(&password))); err != nil {
		return fmt.Errorf("conectar ao Agendador de Tarefas: %w", err)
	}
	rootPath, err := allocBSTR(`\`)
	if err != nil {
		return err
	}
	defer procSysFreeString.Call(rootPath)
	var folder *comObject
	if err := service.call(serviceGetFolder, rootPath, uintptr(unsafe.Pointer(&folder))); err != nil {
		return fmt.Errorf("abrir a pasta de tarefas: %w", err)
	}
	defer folder.release()

	for _, name := range names {
		taskName, err := allocBSTR(name)
		if err != nil {
			return err
		}
		var task *comObject
		getErr := folder.call(folderGetTask, taskName, uintptr(unsafe.Pointer(&task)))
		_, _, _ = procSysFreeString.Call(taskName)
		if getErr != nil {
			// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)
			if errno, ok := getErr.(syscall.Errno); ok && uint32(errno) == 0x80070002 {
				return fmt.Errorf("a tarefa %q não está instalada; registre-a com Install-V2ScheduledTasks.ps1", name)
			}
			return fmt.Errorf("abrir a tarefa %q: %w", name, getErr)
		}
		useErr := use(name, task)
		task.release()
		if useErr != nil {
			return useErr
		}
	}
	return nil
}
