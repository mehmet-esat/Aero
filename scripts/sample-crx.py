"""Makes the signed package that tests extensions.rs, with a key that is thrown away.
Needs openssl on the path: python scripts/sample-crx.py"""
import hashlib
import io
import json
import subprocess
import tempfile
import zipfile
from pathlib import Path

DATA = Path("crates/aero-app/tests/data")
ICON = Path("crates/aero-app/assets/logo/aero-64.png")


def field(number, data):
    def varint(n):
        out = b""
        while n > 127:
            out += bytes([n & 127 | 128])
            n >>= 7
        return out + bytes([n])

    return varint(number << 3 | 2) + varint(len(data)) + data


buffer = io.BytesIO()
with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("manifest.json", json.dumps({
        "manifest_version": 3, "name": "__MSG_appName__", "version": "1.2.0", "default_locale": "en",
        "description": "Sample", "icons": {"64": "icon.png"}, "action": {"default_popup": "popup.html"},
        "permissions": ["storage"], "update_url": "https://clients2.google.com/service/update2/crx"}))
    z.writestr("_locales/en/messages.json", json.dumps({"appName": {"message": "Sample extension"}}))
    z.writestr("_locales/tr/messages.json", json.dumps({"appname": {"message": "Örnek eklenti"}}))
    z.writestr("popup.html", "<!doctype html><p>Merhaba</p>")
    z.write(ICON, "icon.png")
package = buffer.getvalue()

with tempfile.TemporaryDirectory() as tmp:
    pem, der, body, sig = (str(Path(tmp) / n) for n in ("k.pem", "k.der", "body", "sig"))
    run = lambda *a: subprocess.run(["openssl", *a], check=True, capture_output=True)
    run("genrsa", "-out", pem, "2048")
    run("rsa", "-in", pem, "-pubout", "-outform", "DER", "-out", der)
    key = Path(der).read_bytes()
    digest = hashlib.sha256(key).digest()[:16]
    signed = field(1, digest)
    Path(body).write_bytes(b"CRX3 SignedData\0" + len(signed).to_bytes(4, "little") + signed + package)
    run("dgst", "-sha256", "-sign", pem, "-out", sig, body)
    header = field(2, field(1, key) + field(2, Path(sig).read_bytes())) + field(10000, signed)

DATA.mkdir(parents=True, exist_ok=True)
(DATA / "sample.crx").write_bytes(b"Cr24" + (3).to_bytes(4, "little") + len(header).to_bytes(4, "little") + header + package)
(DATA / "sample.id").write_text("".join(chr(97 + n) for b in digest for n in (b >> 4, b & 15)))
