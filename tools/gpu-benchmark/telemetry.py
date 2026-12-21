"""Whole-adapter NVIDIA readings and conservative admission arithmetic (MiB)."""

import csv
import subprocess
from dataclasses import dataclass
from time import monotonic


class Stop(RuntimeError):
    """The run must not start or continue."""


@dataclass(frozen=True)
class Reading:
    uuid: str
    bus: str
    pci_id: int
    name: str
    driver: str
    total: int
    used: int
    free: int
    utilisation: int

    @classmethod
    def parse(cls, row):
        uuid, bus, pci, name, driver, total, used, free, load = row
        reading = cls(uuid, bus, int(pci, 16), name, driver, *map(int, (total, used, free, load)))
        if (not uuid.startswith("GPU-") or not bus or reading.total <= 0
                or not 0 <= reading.used <= reading.total
                or not 0 <= reading.free <= reading.total
                or not 0 <= reading.utilisation <= 100):
            raise Stop("Invalid NVIDIA telemetry")
        return reading

    def matches(self, vendor, device):
        return self.pci_id == (device << 16 | vendor)


def nvidia():
    # A new query per sample prevents a backlog of old pipe output being
    # mistaken for fresh readings. No per-process estimate is assumed on WDDM.
    fields = ("uuid,pci.bus_id,pci.device_id,name,driver_version,"
              "memory.total,memory.used,memory.free,utilization.gpu")
    result = subprocess.run(
        ["nvidia-smi", "--query-gpu=" + fields, "--format=csv,noheader,nounits"],
        check=True, timeout=1, capture_output=True, text=True,
    )
    return [Reading.parse(row) for row in csv.reader(result.stdout.splitlines(), skipinitialspace=True) if row]


def bus_key(bus):
    # wgpu sometimes uses four domain digits, nvidia-smi eight.
    domain, slot, address = bus.split(":")
    return int(domain, 16), int(slot, 16), address.lower()


class Monitor:
    def __init__(self, uuid=None, query=nvidia):
        self.uuid = uuid
        self.query = query
        self.devices = []
        self.previous = None

    def sample(self):
        start = monotonic()
        self.devices = self.query()
        if monotonic() - start >= 1:
            raise Stop("Stale GPU telemetry")
        selected = [d for d in self.devices if self.uuid is None or d.uuid == self.uuid]
        if len(selected) != 1:
            raise Stop("Missing or ambiguous GPU telemetry. Select a unique NVIDIA UUID")
        gpu = selected[0]
        if self.previous and any(getattr(self.previous, key) != getattr(gpu, key)
                                 for key in ("uuid", "bus", "total", "pci_id", "name", "driver")):
            raise Stop("Monitored adapter changed or driver updated")
        self.uuid = gpu.uuid
        self.previous = gpu
        return gpu

    def match(self, vendor, device, bus, backend):
        matches = [d for d in self.devices if d.matches(vendor, device)]
        # wgpu-hal 30 DX12 looks up the first PCI location for a model ID.
        # Two identical boards cannot be distinguished by that lookup.
        if backend == "dx12" and len(matches) > 1:
            raise Stop("Ambiguous DX12 adapters with identical PCI IDs")
        if bus:
            matches = [d for d in matches if bus_key(d.bus) == bus_key(bus)]
        if len(matches) != 1 or matches[0].uuid != self.uuid:
            raise Stop("Rendering adapter differs from monitor or is ambiguous")


@dataclass(frozen=True)
class Budget:
    peak: int
    resize: int = 0
    reserve: int = 2048
    warn_percent: int = 75
    stop_percent: int = 85

    def __post_init__(self):
        if self.peak <= 0 or self.resize < 0 or self.reserve <= 0:
            raise ValueError("Require positive peak and reserve, and nonnegative resize overlap")
        if not 0 < self.warn_percent < self.stop_percent < 100:
            raise ValueError("Require 0 < warn < stop < 100")

    def check(self, gpu, *, preflight=False):
        # Both constraints must hold. Free may exclude driver reservations.
        extra = self.peak + self.resize if preflight else 0
        if ((gpu.used + extra) * 100 >= self.stop_percent * gpu.total
                or gpu.free - extra < self.reserve):
            raise Stop("Insufficient preflight headroom" if preflight else "VRAM limit reached")
        return gpu.used * 100 >= self.warn_percent * gpu.total
