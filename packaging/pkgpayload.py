"""Write the decoded cpio stream of an Apple .pkg's Payload (xar -> pbzx -> cpio) to stdout."""
import sys, struct, zlib, lzma, xml.etree.ElementTree as ET
f = open(sys.argv[1], "rb")
magic, hsize, ver, clen, ulen, alg = struct.unpack(">4sHHQQI", f.read(28))
f.seek(hsize); toc = ET.fromstring(zlib.decompress(f.read(clen))).find("toc")
d = next(fe for fe in toc.findall("file") if fe.find("name").text == "Payload").find("data")
f.seek(hsize + clen + int(d.find("offset").text)); end = f.tell() + int(d.find("length").text)
assert f.read(4) == b"pbzx", "payload is not pbzx"
flags, = struct.unpack(">Q", f.read(8))
out = sys.stdout.buffer
while f.tell() < end and flags & (1 << 24):
    flags, size = struct.unpack(">QQ", f.read(16))
    chunk = f.read(size)
    out.write(lzma.decompress(chunk) if chunk[:6] == b"\xfd7zXZ\x00" else chunk)
