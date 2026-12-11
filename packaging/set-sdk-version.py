"""Set the SDK version stamped in a Mach-O executable (thin or universal), in place.

Usage: set-sdk-version.py <binary> <sdk version, e.g. 27.2>

Zig's linker stamps its own bundled SDK version into LC_BUILD_VERSION whatever SDK it linked
against. macOS reads that stamp to decide which SDK-gated behaviours an app gets, so this writes
the real one: the same edit Apple's `vtool -set-build-version` makes. Sign the binary afterwards.
"""
import struct, sys

FAT_MAGIC, MH_MAGIC_64, LC_BUILD_VERSION = 0xCAFEBABE, 0xFEEDFACF, 0x32
path, version = sys.argv[1], sys.argv[2]
parts = [int(p) for p in version.split(".")] + [0, 0]
packed = (parts[0] << 16) | (parts[1] << 8) | parts[2]

with open(path, "r+b") as f:
    data = f.read()
    if struct.unpack(">I", data[:4])[0] == FAT_MAGIC:
        count = struct.unpack(">I", data[4:8])[0]
        slices = [struct.unpack(">I", data[16 + 20 * i:20 + 20 * i])[0] for i in range(count)]
    else:
        slices = [0]
    for base in slices:
        magic, _, _, _, ncmds = struct.unpack("<IiiII", data[base:base + 20])
        if magic != MH_MAGIC_64:
            sys.exit(f"{path}: slice at {base} is not a 64-bit little-endian Mach-O")
        pos, stamped = base + 32, False
        for _ in range(ncmds):
            cmd, size = struct.unpack("<II", data[pos:pos + 8])
            if cmd == LC_BUILD_VERSION:
                f.seek(pos + 16)  # cmd, cmdsize, platform, minos, then sdk
                f.write(struct.pack("<I", packed))
                stamped = True
            pos += size
        if not stamped:
            sys.exit(f"{path}: slice at {base} has no LC_BUILD_VERSION")
