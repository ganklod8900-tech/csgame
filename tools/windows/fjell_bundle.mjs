// Run node tools/windows/fjell_bundle.mjs after fjell_preview.mjs.
// Prepare an offline Windows kit for hosts that cap individual file transfers.
// No network, admin, scripting engine or unsigned executable bootstrapper needed.
import {readFileSync, writeFileSync, mkdirSync} from "node:fs";
import {createHash} from "node:crypto";
import {strict as assert} from "node:assert";

const name = "Breakwater-Fjell.zip";
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const input = file => readFileSync("dist/fjell/" + file);
const output = (file,bytes) => writeFileSync("dist/fjell/portable/" + file, bytes);
const zip = input(name);
const expected = sha(zip);
assert.equal(new TextDecoder().decode(input(name + ".sha256")), expected + "  " + name + "\n");
const parts = [];
const limit = 8_000_000;
assert(zip.length > 0 && zip.length < 100*limit);
mkdirSync("dist/fjell/portable/Parts", {recursive:true});
const hashes = [];
for(let off = 0; off < zip.length; off += limit) {
    const chunk = zip.subarray(off, off + limit);
    const file = "Parts/" + name + "." + String(parts.length+1).padStart(3,"0");
    output(file,chunk);
    parts.push(file);
    hashes.push(sha(chunk) + "  " + file);
}
output("SHA256SUMS.txt", hashes.join("\r\n")+"\r\n");
output(name + ".sha256", input(name + ".sha256"));
for (const file of ["Breakwater-Fjell-Server.zip","Breakwater-Fjell-Server.zip.sha256"]) {
    output(file,input(file));
}
const windows = path => '"' + path.replaceAll("/","\\") + '"';
const cmd = [
    "@echo off",
    "setlocal EnableExtensions DisableDelayedExpansion",
    'pushd "%~dp0" || exit /b 1',
    "set STATUS=1",
    'if exist "Breakwater-Fjell" goto exists',
    'if exist "' + name + '" goto verify',
    ...parts.map(f => "if not exist " + windows(f) + " goto missing"),
    "echo Assembling the offline Fjell 12 archive...",
    "copy /b " + parts.map(windows).join("+") + ' "' + name + '" >nul || goto writeFailed',
    ":verify",
    'for %%Z in ("' + name + '") do if not "%%~zZ"=="' + zip.length + '" goto corrupt',
    "echo Verifying SHA-256...",
    '"%SystemRoot%\\System32\\certutil.exe" -hashfile "' + name + '" SHA256 | "%SystemRoot%\\System32\\findstr.exe" /i /l /c:"' + expected + '" >nul',
    "if errorlevel 1 goto corrupt",
    'if not exist "%SystemRoot%\\System32\\tar.exe" goto manual',
    "echo Extracting into Breakwater-Fjell...",
    '"%SystemRoot%\\System32\\tar.exe" -xf "' + name + '" || goto extractFailed',
    'if not exist "Breakwater-Fjell\\Fjell.cmd" goto extractFailed',
    'if not exist "Breakwater-Fjell\\breakwater.exe" goto extractFailed',
    'if not exist "Breakwater-Fjell\\assets\\maps\\caldera.glb" goto extractFailed',
    "echo READY. Open Breakwater-Fjell and double-click Fjell.cmd to play.",
    "echo You can also use FjellRange.cmd or CheckGame.cmd.",
    "set STATUS=0",
    "goto finish",
    ":manual",
    "echo Verified. Right-click Breakwater-Fjell.zip and choose Extract All.",
    "echo Open the game folder and double-click Fjell.cmd to play.",
    "set STATUS=0",
    "goto finish",
    ":exists",
    "echo Breakwater-Fjell already exists. No files changed.",
    "echo To reinstall, extract this kit to a new empty folder.",
    "goto finish",
    ":missing",
    "echo Missing files. Use Extract All on the downloaded ZIP before starting.",
    "goto finish",
    ":writeFailed",
    "echo Cannot create the ZIP. Extract the kit in a new writable folder.",
    "goto finish",
    ":corrupt",
    "echo ZIP size or SHA-256 verification failed. Extraction stopped.",
    "echo Check SHA256SUMS.txt or download a fresh copy in an empty folder.",
    "goto finish",
    ":extractFailed",
    "echo Extraction failed. Check disk space and extract the verified ZIP",
    "echo with Windows Explorer in a new folder.",
    ":finish",
    "popd",
    'if /i not "%~1"=="--no-pause" pause',
    "exit /b %STATUS%",
    ""
];
assert(cmd.every(line => /^[\x20-\x7e]{0,4096}$/.test(line)));
output("Unpack.cmd",cmd.join("\r\n"));
output(".gitattributes","* -text\n");
console.log("Ready",parts.length,"parts",zip.length,"bytes",expected);
