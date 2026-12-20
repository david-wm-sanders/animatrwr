"""Shared checks for the Cargo target cleanup commands."""

import hashlib
import json


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()
