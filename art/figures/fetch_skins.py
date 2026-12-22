"""Takes the skin texture out of MakeHuman's CC0 asset pack without downloading all 280 MB
of it: python3 fetch_skins.py CACHE/skins"""

import io
import sys
import urllib.request
import zipfile
from pathlib import Path

PACK = "http://files2.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip"
FILES = ["skins/middleage_caucasian_male/middleage_lightskinned_male_diffuse.png"]


class Remote(io.RawIOBase):
    def __init__(self, url):
        self.url, self.at = url, 0
        head = urllib.request.Request(url, method="HEAD")
        self.size = int(urllib.request.urlopen(head).headers["Content-Length"])

    def seekable(self):
        return True

    def readable(self):
        return True

    def tell(self):
        return self.at

    def seek(self, offset, whence=0):
        self.at = offset + (0, self.at, self.size)[whence]
        return self.at

    def readinto(self, buffer):
        n = min(len(buffer), self.size - self.at)
        if n <= 0:
            return 0
        part = urllib.request.Request(self.url, headers={"Range": f"bytes={self.at}-{self.at + n - 1}"})
        data = urllib.request.urlopen(part).read()
        buffer[: len(data)] = data
        self.at += len(data)
        return len(data)


out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
pack = zipfile.ZipFile(io.BufferedReader(Remote(PACK), 1 << 18))
for name in FILES:
    (out / Path(name).name).write_bytes(pack.read(name))
    print(name)
