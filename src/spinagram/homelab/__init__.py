"""Homelab network diagrams (``type: homelab``): an inventory laid out in the r/homelab style.

The design follows Goblinmine/homelab-diagram (MIT). :mod:`.inventory` holds the schema, :mod:`.builder` the
``Homelab`` diagram, :mod:`.place` the packer and :mod:`.blocks` the building blocks.
"""
from __future__ import annotations

from .builder import Homelab
from .inventory import Lab, dump, from_reference, load

__all__ = ["Homelab", "Lab", "dump", "from_reference", "load"]
