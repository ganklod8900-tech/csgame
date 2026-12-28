// Produce a small portable diagnostics pack and an expanded copy of the released Win64 server.
// node tools/windows/tick_kit.mjs path/to/Breakwater-win64-server.zip [out_folder]
// Only the exact published Alpha 3 archive is accepted. No executable is compiled or patched.
import { readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { strict as assert } from "node:assert";
const digest = input => createHash("sha256").update(input).digest("hex");
const RELEASE = "e0db2c923a202e98bbc4d2c1a99edfaf8574d22623f3e1dae6a9cb4f2fc1bfb9";
const ROOT = "Breakwater-win64-server/";
const source = readFileSync("tools/windows/MatchSetup.html", "utf8");
const zipText = source.slice(source.indexOf("const RoomZip ="), source.indexOf("const Room ="));
const zip = Function('"use strict";\n' + zipText + '\nreturn RoomZip;')();

function launch(hz) {
    assert(hz === 64 || hz === 128);
    return [
        '@echo off',
        'setlocal EnableExtensions DisableDelayedExpansion',
        'pushd "%~dp0.." || exit /b 1',
        'if not exist ".\\breakwater-server.exe" goto missing',
        'if not exist ".\\assets\\maps\\caldera.nav" goto missing',
        'if not exist "user\\checks" mkdir "user\\checks"',
        'if not exist "user\\checks" goto failed',
        ':choose',
        'set "REPORT=user\\checks\\caldera-' + hz + 'hz-%RANDOM%-%RANDOM%.json"',
        'if exist "%REPORT%" goto choose',
        'echo Caldera 07 / ' + hz + ' Hz / bots only / loopback',
        'echo Server simulation, no connected players. Wait for the match to finish.',
        '".\\breakwater-server.exe" --config "%~dp0Caldera.json" --tickrate ' + hz +
            ' --once --metrics "%REPORT%"',
        'if errorlevel 1 goto failed',
        'if not exist "%REPORT%" goto failed',
        'echo In TickLab.html click Open report and choose "%REPORT%".',
        'echo Available reports are in user\\checks under your game or server folder.',
        'pause', 'popd', 'exit /b 0',
        ':missing',
        'echo Extract the TickLab folder next to breakwater-server.exe.',
        'pause', 'popd', 'exit /b 1',
        ':failed',
        'echo Failed to run the server or write the report. Check folder access and available space.',
        'pause', 'popd', 'exit /b 1', ''
    ].join('\r\n');
}
function extras(root) {
    const config = {
        name: "Caldera 07 / Tick Lab", bind: "127.0.0.1:0",
        rules: {mode:"Relay", hz:64, buy:3, live:45, fuse:18, plant:2.5, disarm:5,
                intermission:2, half:2, limit:30, respawn:2.5, speed:1, friendly_fire:false},
        bots:true, difficulty:"Operator", record:null, reports:"user/reports.jsonl",
        stop_after:null, once:true, wait_for_players:0
    };
    const page = readFileSync("tools/windows/TickLab.html","utf8")
        .replace('href="./MatchSetup.html"','href="../MatchSetup.html"')
        .replace(" --map fjell --metrics"," --metrics");
    assert(page.includes('href="../MatchSetup.html"') && !page.includes("--map fjell"));
    const readme = [
        "BREAKWATER   /   TICK LAB   /   WINDOWS x64",
        "",
        "Эти инструменты подходят для клиента и выделенного сервера Alpha 3.",
        "Положите всю папку TickLab рядом с breakwater-server.exe.",
        "В расширенном серверном архиве всё уже лежит на месте.",
        "Запускайте из распакованной папки с правом записи.",
        "",
        "1. Откройте TickLab.html в браузере. На экране показан пример старого замера.",
        "2. Для нового отчёта запустите Measure64.cmd или Measure128.cmd.",
        "   Дождитесь конца матча. Будет выведен путь к новому файлу JSON.",
        "3. В TickLab.html нажмите «Открыть отчёт» и выберите этот файл в user/checks.",
        "4. Выберите раунд или нажмите «К пику». Таблицу можно сохранить в CSV.",
        "",
        "Прогон использует Caldera 07, два отряда ботов, случайный порт на этом ПК,",
        "одинаковые правила при 64 и 128 Гц и завершение после матча.",
        "Запускайте по одному прогону. Встроенный пример получен в других условиях.",
        "Сервер без клиентов не измеряет потери в сети, FPS и задержку управления.",
        "Для проверки соединений откройте MatchSetup.html в папке сервера,",
        "создайте комплект и играйте через Room/Host.cmd и Room/Join.cmd.",
        "Сетевая игра рассчитана на доверенную локальную сеть.",
        "",
        "Исходники проекта и условия теста доступны в github.com/ganklod8900-tech/csgame.",
        "Установка Rust, Blender или дополнительного ПО для отчётов не требуется.", ""
    ].join("\r\n");
    const prefix = root + "TickLab/";
    return {
        [prefix+"TickLab.html"]:page,
        [prefix+"Measure64.cmd"]:launch(64),
        [prefix+"Measure128.cmd"]:launch(128),
        [prefix+"Caldera.json"]:JSON.stringify(config,null,2)+"\n",
        [prefix+"Readme.txt"]:"\ufeff"+readme
    };
}

// The inputs have no ZIP64 entries, encryption, data descriptors or comments.
function index(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
    const short = p => view.getUint16(p, true), word = p => view.getUint32(p, true);
    const e = bytes.length - 22;
    assert.equal(word(e), 0x06054b50);
    assert.equal(short(e+20), 0);
    const start = word(e+16), count = short(e+10);
    assert.equal(start+word(e+12), e);
    assert.equal(count, short(e+8));
    let pos = start;
    const entries = new Map();
    for (let i=0; i<count; i++) {
        assert.equal(word(pos), 0x02014b50);
        const at = word(pos+42), len = short(pos+28), size = word(pos+20);
        const name = String.fromCharCode(...bytes.subarray(pos+46,pos+46+len));
        assert(/^[\w.-]+(\/[\w.-]+)*$/.test(name) && !name.split("/").some(n=>n==="." || n===".."));
        assert(!entries.has(name));
        assert.equal(word(at), 0x04034b50);
        assert.equal(short(at+6) & 9, 0);
        assert.equal(word(at+14), word(pos+16));
        assert.equal(word(at+18), size);
        assert.equal(word(at+22), word(pos+24));
        assert.equal(short(at+8), short(pos+10));
        assert.equal(short(at+26), len);
        assert.equal(String.fromCharCode(...bytes.subarray(at+30,at+30+len)), name);
        const offset = at+30+len+short(at+28);
        assert(offset+size <= start);
        const data = bytes.subarray(offset, offset+size);
        if (short(at+8) === 0) assert.equal(zip.checksum(data), word(pos+16));
        entries.set(name,{pos, at, data});
        pos += 46+len+short(pos+30)+short(pos+32);
    }
    assert.equal(pos,e);
    return {start, count, e, entries};
}
function appendExtras(base, extra) {
    const a = index(base), b = index(extra);
    assert.equal(a.count,23);
    assert.equal(b.count,5);
    const out = new Uint8Array(a.e+extra.length);
    const v = new DataView(out.buffer);
    out.set(base.subarray(0,a.start));
    out.set(extra.subarray(0,b.start),a.start);
    out.set(base.subarray(a.start,a.e),a.start+b.start);
    out.set(extra.subarray(b.start),a.e+b.start);
    for (const entry of b.entries.values()) v.setUint32(a.e+entry.pos+42,a.start+entry.at,true);
    const e = out.length-22;
    v.setUint16(e+8,a.count+b.count,true);
    v.setUint16(e+10,a.count+b.count,true);
    v.setUint32(e+12,e-a.start-b.start,true);
    v.setUint32(e+16,a.start+b.start,true);
    const result = index(out);
    assert.equal(result.count,a.count+b.count);
    assert(result.entries.has(ROOT+"breakwater-server.exe"));
    for (const [name, old] of a.entries) {
        assert.equal(result.entries.get(name).at,old.at);
    }
    // Original compressed payloads, local names and headers must all be byte-identical.
    assert(out.subarray(0,a.start).every((v,i)=>base[i]===v));
    return out;
}
const original = readFileSync(process.argv[2]);
assert.equal(digest(original),RELEASE);
const path = process.argv[3] || "dist/tick-lab";
mkdirSync(path,{recursive:true});
function save(file, bytes) {
    const checksum = digest(bytes);
    writeFileSync(join(path,file),bytes);
    writeFileSync(join(path,file+".sha256"),checksum+"  "+file+"\n");
    console.log(file,bytes.length,checksum);
}
const patch = zip.make(extras(""));
assert.equal(index(patch).count,5);
save("Breakwater-TickLab.zip",patch);
save("Breakwater-win64-server-TickLab.zip",appendExtras(original,zip.make(extras(ROOT))));
