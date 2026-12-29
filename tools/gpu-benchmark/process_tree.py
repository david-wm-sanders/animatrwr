"""Start the workload only after the supervisor owns its process tree."""

import os
import signal
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path


if os.name == "nt":
    import ctypes as ct
    from ctypes import wintypes as win

    class Limits(ct.Structure):
        # JOBOBJECT_EXTENDED_LIMIT_INFORMATION, including the fields required
        # for Windows to validate the structure size on 32- and 64-bit hosts.
        _fields_ = [
            ("cpu_limits", ct.c_longlong * 2),
            ("flags", win.DWORD),
            ("working_set", ct.c_size_t * 2),
            ("active", win.DWORD),
            ("affinity", ct.c_size_t),
            ("priority", win.DWORD),
            ("scheduling", win.DWORD),
            ("io", ct.c_ulonglong * 6),
            ("memory", ct.c_size_t * 4),
        ]

    kernel = ct.WinDLL("kernel32", use_last_error=True)

    def bind(name, result, *args):
        func = getattr(kernel, name)
        func.argtypes, func.restype = args, result
        return func

    create = bind("CreateJobObjectW", win.HANDLE, ct.c_void_p, win.LPCWSTR)
    set_info = bind("SetInformationJobObject", win.BOOL, win.HANDLE, ct.c_int,
                    ct.POINTER(Limits), win.DWORD)
    assign = bind("AssignProcessToJobObject", win.BOOL, win.HANDLE, win.HANDLE)
    close = bind("CloseHandle", win.BOOL, win.HANDLE)

    def own(process):
        job = create(None, None)
        if not job:
            raise ct.WinError(ct.get_last_error())
        # JobObjectExtendedLimitInformation, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE.
        limits = Limits(flags=0x2000)
        if not set_info(job, 9, ct.byref(limits), ct.sizeof(limits)) or not assign(
                job, int(process._handle)):
            error = ct.get_last_error()
            close(job)
            raise ct.WinError(error)
        return lambda: close(job)
else:
    def own(process):
        def terminate_group():
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        return terminate_group


@contextmanager
def exclusive(path):
    """Only one benchmark tree per checkout, including its recovery window."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a+b") as lock:
        lock.seek(0)
        try:
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise OSError(f"Cannot acquire benchmark lock {path}") from exc
        # The OS drops the lock when this handle closes, even on a crash.
        yield


@contextmanager
def launch(command, directory, backend, grace, case, queue_depth=1):
    env = {**os.environ, "WGPU_BACKEND": backend, "RWR_GPU_GUARD": str(directory),
           "RWR_GPU_CASE": case, "RWR_GPU_QUEUE_DEPTH": str(queue_depth)}
    with (directory / "stdout.log").open("xb") as out, (directory / "stderr.log").open("xb") as err:
        # Gate the wrapper itself so even a fast child cannot start outside
        # the job. No shell, name-based killing or process enumeration.
        process = subprocess.Popen(
            [sys.executable, "-I", "-B", str(Path(__file__).resolve()), *command],
            stdin=subprocess.PIPE, stdout=out, stderr=err, env=env,
            start_new_session=os.name != "nt",
        )
        release = None
        try:
            release = own(process)
            process.stdin.write(b"1")
            process.stdin.close()
            yield process
        finally:
            try:
                if process.poll() is None:
                    (directory / "STOP").touch()
                    try:
                        process.wait(timeout=grace)
                    except subprocess.TimeoutExpired:
                        pass
            finally:
                if release:
                    release()
                if process.poll() is None:
                    process.kill()
                process.wait(timeout=5)
                process.stdin.close()


if __name__ == "__main__":
    if sys.stdin.buffer.read(1) != b"1":
        sys.exit(1)
    with subprocess.Popen(sys.argv[1:], stdin=subprocess.DEVNULL) as workload:
        # The supervisor owns this wrapper, but the renderer owns the GPU context.
        root = Path(os.environ["RWR_GPU_GUARD"])
        pending = root / "workload.pid.tmp"
        pending.write_text(str(workload.pid), encoding="ascii")
        pending.replace(root / "workload.pid")
        sys.exit(workload.wait())
