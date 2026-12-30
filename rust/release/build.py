"""Сборка для пользователей: py -3.12 rust/release/build.py [--no-cargo]. Итог — rust/release/build: установщик, zip и version.json.
Своя папка сборки target/public."""
import ctypes, glob, json, os, shutil, struct, subprocess, sys, time, zipfile
from ctypes import wintypes as W
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
REPO = os.path.dirname(ROOT)  # лицензия, переводы, картинки острова
OUT = os.path.join(HERE, "build"); SRC = os.path.join(OUT, "LiquidDesktop"); HOME = os.path.expanduser("~")
VER = next(l.split('"')[1] for l in open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8") if l.startswith("version"))
BUILD = time.strftime("%Y%m%d.%H%M")
EXE = os.path.join(ROOT, r"target\public\release\liquid-desktop.exe")

if "--no-cargo" not in sys.argv:
    env = dict(os.environ, PATH=os.path.join(HOME, r".cargo\bin") + ";" + os.environ["PATH"])
    # пути этого компьютера в программу не попадают
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([f"--remap-path-prefix={HOME}=~", f"--remap-path-prefix={ROOT}=src", "-Cstrip=symbols", "-Clink-arg=-Wl,-Map=" + os.path.join(ROOT, r"target\public\liquid-desktop.map")])  # карта функций остаётся у нас: по ней читаем адреса из записи о вылете
    subprocess.run([os.path.join(HOME, r".cargo\bin\cargo.exe"), "build", "--release", "--features", "public", "--bin", "liquid-desktop", "--target-dir", os.path.join(ROOT, r"target\public")], cwd=ROOT, env=env, check=True)

os.makedirs(OUT, exist_ok=True)  # сама папка остаётся: её может держать открытая песочница
for f in ("LiquidDesktop-setup.exe", "LiquidDesktop-portable-win64.zip", "version.json"):
    if os.path.exists(os.path.join(OUT, f)): os.remove(os.path.join(OUT, f))
if os.path.isdir(SRC): shutil.rmtree(SRC)
os.makedirs(os.path.join(SRC, "desktop-widgets")); os.makedirs(os.path.join(SRC, "dynamic-island"))
def cp(a, b): shutil.copyfile(a, os.path.join(SRC, b))
cp(EXE, "liquid-desktop.exe"); cp(os.path.join(REPO, "LICENSE"), "LICENSE")
subprocess.run([sys.executable, os.path.join(REPO, r"tools\make_ico.py"), os.path.join(SRC, "liquid.ico")], check=True)
# только перечисленное: личные config.json, журналы и ключи попасть не могут
for d in ("desktop-widgets", "dynamic-island"):
    for l in ("en", "uk", "es"): cp(os.path.join(REPO, d, f"lang_{l}.json"), os.path.join(d, f"lang_{l}.json"))
shutil.copytree(os.path.join(REPO, r"desktop-widgets\island_previews"), os.path.join(SRC, r"desktop-widgets\island_previews"))
for n, a in (("Start widgets", ""), ("Start Dynamic Island", " --island")):
    open(os.path.join(SRC, n + ".bat"), "w", newline="\r\n").write(f'@echo off\nstart "" "%~dp0liquid-desktop.exe"{a}\n')

# значок и сведения о версии внутрь exe
def version_info():
    def block(key, value=b"", text=False, kids=b"", n=None):
        h = struct.pack("<HH", (len(value) // 2 if text else len(value)) if n is None else n, int(text)) + (key + "\0").encode("utf-16le")
        h += b"\0" * (-(len(h) + 2) % 4)
        b = h + value
        if kids: b += b"\0" * (-(len(b) + 2) % 4) + kids
        return struct.pack("<H", len(b) + 2) + b
    def join(v): return b"".join(x + b"\0" * (-len(x) % 4) for x in v)
    a, b, c = map(int, VER.split("."))
    fixed = struct.pack("<13I", 0xFEEF04BD, 0x10000, a << 16 | b, c << 16, a << 16 | b, c << 16, 0x3F, 0, 0x40004, 1, 0, 0, 0)
    s = join(block(k, (v + "\0").encode("utf-16le"), True) for k, v in {"CompanyName": "Hirtou", "FileDescription": "Liquid Desktop", "FileVersion": VER, "InternalName": "liquid-desktop", "LegalCopyright": "(c) 2026 Hirtou", "OriginalFilename": "liquid-desktop.exe", "ProductName": "Liquid Desktop", "ProductVersion": f"{VER} beta ({BUILD})"}.items())
    return block("VS_VERSION_INFO", fixed, False, join([block("StringFileInfo", b"", True, block("040904B0", b"", True, s)), block("VarFileInfo", b"", True, block("Translation", struct.pack("<HH", 0x409, 1200)))]))
def resources(exe, ico):
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.BeginUpdateResourceW.restype = W.HANDLE; k.BeginUpdateResourceW.argtypes = [W.LPCWSTR, W.BOOL]
    k.UpdateResourceW.argtypes = [W.HANDLE, ctypes.c_void_p, ctypes.c_void_p, W.WORD, ctypes.c_char_p, W.DWORD]; k.EndUpdateResourceW.argtypes = [W.HANDLE, W.BOOL]
    d = open(ico, "rb").read(); n = struct.unpack_from("<H", d, 4)[0]; group = struct.pack("<HHH", 0, 1, n); put = []
    for i in range(n):
        e = struct.unpack_from("<BBBBHHII", d, 6 + 16 * i)
        put.append((3, i + 1, d[e[7]:e[7] + e[6]])); group += struct.pack("<BBBBHHIH", *e[:7], i + 1)
    h = k.BeginUpdateResourceW(exe, False)
    for t, i, b in put + [(14, 1, group), (16, 1, version_info())]:
        if not k.UpdateResourceW(h, t, i, 0x409, b, len(b)): raise ctypes.WinError(ctypes.get_last_error())
    if not k.EndUpdateResourceW(h, False): raise ctypes.WinError(ctypes.get_last_error())
resources(os.path.join(SRC, "liquid-desktop.exe"), os.path.join(SRC, "liquid.ico"))

for d in (OUT, SRC): open(os.path.join(d, "version.json"), "w").write(json.dumps({"build": BUILD}))
with zipfile.ZipFile(os.path.join(OUT, "LiquidDesktop-portable-win64.zip"), "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for p in glob.glob(SRC + "/**", recursive=True):
        if os.path.isfile(p): z.write(p, os.path.relpath(p, OUT))
iscc = os.path.expandvars(r"%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe")
tmp = os.path.join(ROOT, r"target\setup"); os.makedirs(tmp, exist_ok=True)
for n in range(5):  # антивирус на миг занимает свежий файл — повторить
    if subprocess.run([iscc, "/Q", f"/DSrc={SRC}", f"/DOut={tmp}", f"/DBuild={BUILD}", f"/DAppNum={VER}", os.path.join(HERE, "installer.iss")]).returncode == 0: break
    time.sleep(3)
else: sys.exit("установщик не собрался")
shutil.copyfile(os.path.join(tmp, "LiquidDesktop-setup.exe"), os.path.join(OUT, "LiquidDesktop-setup.exe"))
for f in sorted(os.listdir(OUT)):
    p = os.path.join(OUT, f)
    if os.path.isfile(p): print(f"{os.path.getsize(p) / 1e6:8.2f} МБ  {f}")
print("сборка", BUILD, "версия", VER)
