"""Read dedicated GPU memory for one Windows workload, in bytes."""

import ctypes as ct
import os
import re


def dedicated_bytes(pid):
    """None means no counter instance for this PID in a valid snapshot."""
    if os.name != "nt":
        raise OSError("GPU Process Memory counters require Windows")
    return process_total(pid, _snapshot())


def process_total(pid, counters):
    # A process can have one instance per physical adapter. Count only
    # its allocations, even if another copy of the same executable is open.
    total = None
    valid = False
    for name, status, value in counters:
        match = re.match(r"pid_(\d+)_luid_", name, re.IGNORECASE)
        if not match:
            continue
        if status not in (0, 1) or value < 0:  # PDH_CSTATUS_VALID_DATA / NEW_DATA
            if int(match[1]) == pid:
                raise OSError("Invalid workload GPU memory counter")
            continue
        valid = True
        if int(match[1]) == pid:
            total = (total or 0) + value
    if not valid:
        raise OSError("No valid GPU process counters")
    return total


class _Item(ct.Structure):
    # PDH_FMT_COUNTERVALUE_ITEM_W with the PDH_FMT_LARGE union member.
    class Value(ct.Structure):
        _fields_ = [("status", ct.c_uint32), ("bytes", ct.c_int64)]

    _fields_ = [("name", ct.c_wchar_p), ("value", Value)]


def _snapshot():
    # Open a fresh query so processes that have exited don't leave stale
    # instances in a previously expanded wildcard. No PowerShell subprocess.
    pdh = ct.WinDLL("pdh")
    query, counter = ct.c_void_p(), ct.c_void_p()
    size, count = ct.c_uint32(), ct.c_uint32()

    def check(status):
        if status:
            raise OSError(f"GPU Process Memory query failed (0x{status & 0xffffffff:08x})")

    check(pdh.PdhOpenQueryW(None, ct.c_size_t(0), ct.byref(query)))
    try:
        path = r"\GPU Process Memory(*)\Dedicated Usage"
        check(pdh.PdhAddEnglishCounterW(query, path, ct.c_size_t(0), ct.byref(counter)))
        check(pdh.PdhCollectQueryData(query))
        args = counter, 0x400, ct.byref(size), ct.byref(count)  # PDH_FMT_LARGE
        status = pdh.PdhGetFormattedCounterArrayW(*args, None)
        if status & 0xffffffff != 0x800007D2:  # PDH_MORE_DATA
            check(status)
            return []
        buffer = ct.create_string_buffer(size.value)
        check(pdh.PdhGetFormattedCounterArrayW(*args, buffer))
        items = (_Item * count.value).from_buffer(buffer)
        return [(item.name, item.value.status, item.value.bytes) for item in items]
    finally:
        pdh.PdhCloseQuery(query)
