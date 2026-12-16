(() => {
  "use strict";

  const MAGIC = new Uint8Array([0x4f, 0x4d, 0x4e, 0x49]); // "OMNI"
  const CMD = {
    INFO: 0x01,
    LIST_APPS: 0x02,
    LIST_VAULT: 0x03,
    UPLOAD_START: 0x04,
    UPLOAD_CHUNK: 0x05,
    UPLOAD_END: 0x06,
    DELETE_FILE: 0x07,
    SYNC_TIME: 0x08,
    LAUNCH_APP: 0x09,
    CLEAR_SLOT: 0x0a,
    REBOOT: 0x0b,
    SCREENSHOT: 0x0c,
    LIST_DIR: 0x0e,
  };

  const I18N = {
    en: {
      title: "Omni Web Studio",
      subtitle: "Cross-platform USB Serial studio (Windows, Linux, macOS)",
      connected: "Connected",
      disconnected: "Disconnected",
      connect: "Connect USB",
      disconnect: "Disconnect",
      no_webserial: "Web Serial API requires Chrome, Edge, or Brave on desktop (Windows, Linux, or macOS).",
      device: "Device",
      sync_rtc: "Sync Clock",
      screenshot: "Screenshot",
      refresh: "Refresh",
      battery: "Battery",
      cpu: "CPU",
      sd: "microSD",
      firmware: "Omni OS",
      slots_title: "32 MB Flash Cache (6 x 4 MB)",
      apps_title: "SD Apps (.bin & .ico)",
      upload_bin: "Upload .bin / .png / .ico",
      drop_apps: "Drop .bin firmwares or .png / .ico icons here",
      icon_guide: "App icons are stored on the microSD card (/APPS or /, never in Flash). Any .png or .ico name works: margins are trimmed, transparency is kept, and it converts to 48x48 .ICO on the fly. On the watch, open Apps > tap the app > Choose Icon to pick and rename it automatically.",
      vault_title: "Obsidian Vault (/VAULT)",
      upload_md: "Upload .md",
      drop_vault: "Drop Obsidian .md notes here",
      sd_files_title: "SD Card Files",
      upload_any: "Upload Files",
      drop_sd: "Drop .mp3 or any files into this SD folder",
      github_title: "GitHub Releases",
      check_updates: "Check Updates",
      add: "Add",
      launch: "Launch",
      del: "Delete",
      clear: "Clear",
      empty: "Empty",
      instant: "FLASH",
      install: "Install",
      download: "Download PNG",
      close: "Close",
      uploading: "Uploading",
      synced: "RTC synced",
    },
    fr: {
      title: "Omni Web Studio",
      subtitle: "Studio USB Serial multiplateforme (Windows, Linux, macOS)",
      connected: "Connecté",
      disconnected: "Déconnecté",
      connect: "Connecter USB",
      disconnect: "Déconnecter",
      no_webserial: "Web Serial nécessite Chrome, Edge ou Brave sur ordinateur (Windows, Linux ou macOS).",
      device: "Appareil",
      sync_rtc: "Synchro Heure",
      screenshot: "Capture",
      refresh: "Actualiser",
      battery: "Batterie",
      cpu: "CPU",
      sd: "microSD",
      firmware: "Omni OS",
      slots_title: "Cache Flash 32 Mo (6 x 4 Mo)",
      apps_title: "Apps SD (.bin & .ico)",
      upload_bin: "Envoyer .bin / .png / .ico",
      drop_apps: "Déposez vos firmwares .bin ou icônes .png / .ico ici",
      icon_guide: "Les icônes d'apps sont stockées sur la carte microSD (/APPS ou /, jamais en Flash). Peu importe le nom du .png ou .ico : marges vides retirées, transparence conservée et conversion en .ICO 48x48 à la volée. Sur la montre, ouvrez Apps > touchez l'app > Choisir icône pour la sélectionner et la renommer automatiquement.",
      vault_title: "Coffre Obsidian (/VAULT)",
      upload_md: "Envoyer .md",
      drop_vault: "Déposez vos notes Obsidian .md ici",
      sd_files_title: "Fichiers carte SD",
      upload_any: "Envoyer fichiers",
      drop_sd: "Déposez vos .mp3 ou tout fichier dans ce dossier SD",
      github_title: "Releases GitHub",
      check_updates: "Vérifier",
      add: "Ajouter",
      launch: "Lancer",
      del: "Suppr.",
      clear: "Vider",
      empty: "Vide",
      instant: "FLASH",
      install: "Installer",
      download: "Télécharger PNG",
      close: "Fermer",
      uploading: "Envoi",
      synced: "Horloge synchronisée",
    },
  };

  let lang = navigator.language && navigator.language.toLowerCase().startsWith("fr") ? "fr" : "en";
  let port = null;
  let reader = null;
  let writer = null;
  let rxQueue = new Uint8Array(0);
  let busy = false;
  let ghRepos = loadRepos();

  const $ = (id) => document.getElementById(id);

  function t(key) {
    return (I18N[lang] && I18N[lang][key]) || I18N.en[key] || key;
  }

  function applyI18n() {
    document.documentElement.lang = lang;
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const k = el.getAttribute("data-i18n");
      el.textContent = t(k);
    });
    updateConnectionUI();
    renderGitHubList();
  }

  function loadRepos() {
    try {
      const raw = localStorage.getItem("omni_web_gh_repos");
      if (raw) return JSON.parse(raw);
    } catch (_) {}
    return [
      { slug: "infinition/waveshare-watch-rs", fat: "WATCH.BIN", tag: null, binUrl: null, size: 0 },
      { slug: "robin3951/waveshare_amoled_smartwatch", fat: "CHRONOS.BIN", tag: null, binUrl: null, size: 0 },
    ];
  }

  function saveRepos() {
    try {
      localStorage.setItem("omni_web_gh_repos", JSON.stringify(ghRepos));
    } catch (_) {}
  }

  function sanitizeFat83(name, forcedExt) {
    const dot = name.lastIndexOf(".");
    const rawBase = (dot >= 0 ? name.slice(0, dot) : name).toUpperCase().replace(/[^A-Z0-9_]/g, "").slice(0, 8);
    const rawExt = (forcedExt || (dot >= 0 ? name.slice(dot + 1) : "")).toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, 3);
    const base = rawBase || "FILE";
    return rawExt ? `${base}.${rawExt}` : base;
  }

  function appendRx(chunk) {
    const merged = new Uint8Array(rxQueue.length + chunk.length);
    merged.set(rxQueue, 0);
    merged.set(chunk, rxQueue.length);
    rxQueue = merged;
  }

  function findMagic(bytes, extraByte) {
    const end = bytes.length - (extraByte !== undefined ? 4 : 3);
    for (let i = 0; i < end; i++) {
      if (
        bytes[i] === 0x4f &&
        bytes[i + 1] === 0x4d &&
        bytes[i + 2] === 0x4e &&
        bytes[i + 3] === 0x49 &&
        (extraByte === undefined || bytes[i + 4] === extraByte)
      ) {
        return i;
      }
    }
    return -1;
  }

  async function readMore(deadline) {
    const remaining = deadline - Date.now();
    if (remaining <= 0) throw new Error("Timeout");
    const timer = new Promise((_, rej) => setTimeout(() => rej(new Error("Timeout")), remaining));
    const res = await Promise.race([reader.read(), timer]);
    if (res.done) throw new Error("Disconnected");
    if (res.value) appendRx(res.value);
  }

  async function sendCommand(cmd, payload = new Uint8Array(0), timeoutMs = 3000) {
    if (!writer || !reader) throw new Error("Not connected");
    rxQueue = new Uint8Array(0);
    const frame = new Uint8Array(7 + payload.length);
    frame.set(MAGIC, 0);
    frame[4] = cmd;
    frame[5] = payload.length & 0xff;
    frame[6] = (payload.length >> 8) & 0xff;
    frame.set(payload, 7);
    await writer.write(frame);

    const deadline = Date.now() + timeoutMs;
    while (true) {
      const idx = findMagic(rxQueue);
      if (idx >= 0 && rxQueue.length >= idx + 7) {
        const status = rxQueue[idx + 4];
        const len = rxQueue[idx + 5] | (rxQueue[idx + 6] << 8);
        if (rxQueue.length >= idx + 7 + len) {
          const body = rxQueue.slice(idx + 7, idx + 7 + len);
          rxQueue = rxQueue.slice(idx + 7 + len);
          if (status !== 0x80) {
            throw new Error(new TextDecoder().decode(body) || "Device error");
          }
          return body;
        }
      }
      await readMore(deadline);
    }
  }

  function setStatus(text, pct) {
    const bar = $("statusBar");
    if (!text) {
      bar.classList.add("hidden");
      return;
    }
    bar.classList.remove("hidden");
    $("statusText").textContent = text;
    const prog = $("progressBar");
    if (pct === null || pct === undefined) {
      prog.classList.add("hidden");
    } else {
      prog.classList.remove("hidden");
      prog.value = Math.round(pct * 100);
    }
  }

  function updateConnectionUI() {
    const connected = Boolean(port);
    const badge = $("connBadge");
    badge.textContent = connected ? t("connected") : t("disconnected");
    badge.className = `badge ${connected ? "badge-online" : "badge-offline"}`;
    $("connectBtn").textContent = connected ? t("disconnect") : t("connect");
    $("syncTimeBtn").disabled = !connected || busy;
    $("shotBtn").disabled = !connected || busy;
    $("refreshBtn").disabled = !connected || busy;
  }

  async function connectToggle() {
    if (port) {
      try {
        if (reader) await reader.cancel();
        if (writer) writer.releaseLock();
        await port.close();
      } catch (_) {}
      port = reader = writer = null;
      updateConnectionUI();
      return;
    }
    try {
      port = await navigator.serial.requestPort();
      await port.open({ baudRate: 115200 });
      reader = port.readable.getReader();
      writer = port.writable.getWriter();
      updateConnectionUI();
      await refreshAll();
    } catch (err) {
      port = reader = writer = null;
      updateConnectionUI();
      if (err && err.name !== "NotFoundError") setStatus(err.message, null);
    }
  }

  async function refreshAll() {
    if (!port || busy) return;
    busy = true;
    updateConnectionUI();
    try {
      const dec = new TextDecoder();
      const info = JSON.parse(dec.decode(await sendCommand(CMD.INFO)));
      const apps = JSON.parse(dec.decode(await sendCommand(CMD.LIST_APPS)));
      const notes = JSON.parse(dec.decode(await sendCommand(CMD.LIST_VAULT)));
      const parsedSd = parseInt($("sdDirSelect").value, 10);
      const sdCode = Number.isNaN(parsedSd) ? 3 : parsedSd;
      const sdItems = JSON.parse(dec.decode(await sendCommand(CMD.LIST_DIR, new Uint8Array([sdCode]))));
      renderTelemetry(info);
      renderApps(apps);
      renderVault(notes);
      renderSdFiles(sdItems, sdCode);
      setStatus("", null);
    } catch (err) {
      setStatus(err.message, null);
    } finally {
      busy = false;
      updateConnectionUI();
    }
  }

  function renderTelemetry(info) {
    $("statBatt").textContent = `${info.batt_pct}% (${info.batt_mv} mV)`;
    $("statCpu").textContent = `${info.cpu_mhz} MHz`;
    $("statSd").textContent = `${(info.sd_mb / 1024).toFixed(1)} GB`;
    $("statVer").textContent = `v${info.version}`;
    const grid = $("slotsGrid");
    grid.innerHTML = "";
    for (const s of info.slots || []) {
      const tile = document.createElement("div");
      tile.className = `slot-tile${s.occupied ? " occupied" : ""}`;
      const title = document.createElement("strong");
      title.textContent = `ota_${s.slot}: ${s.occupied ? s.name : t("empty")}`;
      const meta = document.createElement("span");
      meta.className = "slot-meta";
      const capLabel = `${s.cap_mb || 4} MB`;
      meta.textContent = s.occupied ? `${Math.round(s.size / 1024)} KB / ${capLabel} | ${s.crc}` : capLabel;
      tile.append(title, meta);
      if (s.occupied) {
        const clr = document.createElement("button");
        clr.className = "btn btn-ghost";
        clr.type = "button";
        clr.textContent = t("clear");
        clr.addEventListener("click", async () => {
          await sendCommand(CMD.CLEAR_SLOT, new Uint8Array([s.slot]));
          await refreshAll();
        });
        tile.append(clr);
      }
      grid.append(tile);
    }
  }

  function renderApps(apps) {
    const ul = $("appsList");
    ul.innerHTML = "";
    for (const a of apps) {
      const li = document.createElement("li");
      li.className = "item-row";
      const info = document.createElement("div");
      info.className = "item-info";
      const nm = document.createElement("span");
      nm.className = "item-name";
      nm.textContent = a.name;
      const sub = document.createElement("span");
      sub.className = "item-sub";
      sub.textContent = `${Math.round(a.size / 1024)} KB${a.slot >= 0 ? ` | ${t("instant")} (ota_${a.slot})` : ""}`;
      info.append(nm, sub);
      const acts = document.createElement("div");
      acts.className = "card-actions";
      const runBtn = document.createElement("button");
      runBtn.className = "btn btn-primary";
      runBtn.type = "button";
      runBtn.textContent = t("launch");
      runBtn.addEventListener("click", async () => {
        await sendCommand(CMD.LAUNCH_APP, new Uint8Array([a.idx]));
        setStatus(`Launching ${a.name}...`, null);
      });
      const delBtn = document.createElement("button");
      delBtn.className = "btn btn-danger";
      delBtn.type = "button";
      delBtn.textContent = t("del");
      delBtn.addEventListener("click", async () => {
        const enc = new TextEncoder().encode(a.name);
        const pl = new Uint8Array(1 + enc.length);
        pl[0] = 0;
        pl.set(enc, 1);
        await sendCommand(CMD.DELETE_FILE, pl);
        await refreshAll();
      });
      acts.append(runBtn, delBtn);
      li.append(info, acts);
      ul.append(li);
    }
  }

  function renderVault(notes) {
    const ul = $("vaultList");
    ul.innerHTML = "";
    for (const n of notes) {
      const li = document.createElement("li");
      li.className = "item-row";
      const info = document.createElement("div");
      info.className = "item-info";
      const nm = document.createElement("span");
      nm.className = "item-name";
      nm.textContent = n.name;
      const sub = document.createElement("span");
      sub.className = "item-sub";
      sub.textContent = `${n.size} B`;
      info.append(nm, sub);
      const delBtn = document.createElement("button");
      delBtn.className = "btn btn-danger";
      delBtn.type = "button";
      delBtn.textContent = t("del");
      delBtn.addEventListener("click", async () => {
        const enc = new TextEncoder().encode(n.name);
        const pl = new Uint8Array(1 + enc.length);
        pl[0] = 1;
        pl.set(enc, 1);
        await sendCommand(CMD.DELETE_FILE, pl);
        await refreshAll();
      });
      li.append(info, delBtn);
      ul.append(li);
    }
  }

  function renderSdFiles(items, dirCode) {
    const ul = $("sdFilesList");
    ul.innerHTML = "";
    for (const f of items) {
      const li = document.createElement("li");
      li.className = "item-row";
      const info = document.createElement("div");
      info.className = "item-info";
      const nm = document.createElement("span");
      nm.className = "item-name";
      nm.textContent = f.is_dir ? `${f.name}/` : f.name;
      const sub = document.createElement("span");
      sub.className = "item-sub";
      sub.textContent = f.is_dir ? "DIR" : (f.size >= 1048576 ? `${(f.size / 1048576).toFixed(2)} MB` : `${Math.max(1, Math.round(f.size / 1024))} KB`);
      info.append(nm, sub);
      li.append(info);
      if (!f.is_dir) {
        const delBtn = document.createElement("button");
        delBtn.className = "btn btn-danger";
        delBtn.type = "button";
        delBtn.textContent = t("del");
        delBtn.addEventListener("click", async () => {
          const enc = new TextEncoder().encode(f.name);
          const pl = new Uint8Array(1 + enc.length);
          pl[0] = dirCode;
          pl.set(enc, 1);
          await sendCommand(CMD.DELETE_FILE, pl);
          await refreshAll();
        });
        li.append(delBtn);
      }
      ul.append(li);
    }
  }

  async function decodeImageElement(file) {
    try {
      return await createImageBitmap(file);
    } catch (_) {
      return await new Promise((resolve, reject) => {
        const url = URL.createObjectURL(file);
        const img = new Image();
        img.onload = () => {
          URL.revokeObjectURL(url);
          resolve(img);
        };
        img.onerror = () => {
          URL.revokeObjectURL(url);
          reject(new Error("Unsupported image"));
        };
        img.src = url;
      });
    }
  }

  async function convertImageToRgb565(file) {
    let bmp;
    try {
      bmp = await decodeImageElement(file);
    } catch (_) {
      const raw = new Uint8Array(await file.arrayBuffer());
      if (raw.length === 4608 || (raw.length === 6916 && raw[0] === 0x4f && raw[1] === 0x49 && raw[2] === 0x41 && raw[3] === 0x31)) {
        return raw;
      }
      throw new Error("Unsupported icon format");
    }

    const srcW = bmp.naturalWidth || bmp.width;
    const srcH = bmp.naturalHeight || bmp.height;
    const workScale = Math.min(1, 512 / Math.max(1, srcW, srcH));
    const workW = Math.max(1, Math.round(srcW * workScale));
    const workH = Math.max(1, Math.round(srcH * workScale));

    const work = document.createElement("canvas");
    work.width = workW;
    work.height = workH;
    const wctx = work.getContext("2d");
    wctx.drawImage(bmp, 0, 0, workW, workH);
    const wdata = wctx.getImageData(0, 0, workW, workH).data;

    let minX = workW;
    let minY = workH;
    let maxX = -1;
    let maxY = -1;
    for (let y = 0; y < workH; y++) {
      for (let x = 0; x < workW; x++) {
        const a = wdata[(y * workW + x) * 4 + 3];
        if (a > 16) {
          if (x < minX) minX = x;
          if (x > maxX) maxX = x;
          if (y < minY) minY = y;
          if (y > maxY) maxY = y;
        }
      }
    }

    const sx = maxX >= minX ? minX : 0;
    const sy = maxY >= minY ? minY : 0;
    const sw = maxX >= minX ? maxX - minX + 1 : workW;
    const sh = maxY >= minY ? maxY - minY + 1 : workH;

    const dim = 48;
    const c = document.createElement("canvas");
    c.width = dim;
    c.height = dim;
    const ctx = c.getContext("2d");
    ctx.clearRect(0, 0, dim, dim);
    const fit = Math.min(dim / sw, dim / sh);
    const dw = sw * fit;
    const dh = sh * fit;
    const dx = (dim - dw) / 2;
    const dy = (dim - dh) / 2;
    ctx.drawImage(work, sx, sy, sw, sh, dx, dy, dw, dh);

    const rgba = ctx.getImageData(0, 0, dim, dim).data;
    const out = new Uint8Array(4 + dim * dim * 3);
    out[0] = 0x4f; // 'O'
    out[1] = 0x49; // 'I'
    out[2] = 0x41; // 'A'
    out[3] = 0x31; // '1'
    const alphaOff = 4 + dim * dim * 2;
    for (let i = 0; i < dim * dim; i++) {
      const a = rgba[i * 4 + 3];
      out[alphaOff + i] = a;
      if (a === 0) {
        out[4 + i * 2] = 0;
        out[4 + i * 2 + 1] = 0;
      } else {
        const r = rgba[i * 4] >> 3;
        const g = rgba[i * 4 + 1] >> 2;
        const b = rgba[i * 4 + 2] >> 3;
        const v = (r << 11) | (g << 5) | b;
        out[4 + i * 2] = (v >> 8) & 0xff;
        out[4 + i * 2 + 1] = v & 0xff;
      }
    }
    return out;
  }

  async function uploadBuffer(dirCode, fatName, bytes) {
    busy = true;
    updateConnectionUI();
    try {
      const enc = new TextEncoder().encode(fatName);
      const startPl = new Uint8Array(1 + enc.length);
      startPl[0] = dirCode;
      startPl.set(enc, 1);
      await sendCommand(CMD.UPLOAD_START, startPl, 8000);
      const CHUNK = 2048;
      for (let off = 0; off < bytes.length; off += CHUNK) {
        const slice = bytes.subarray(off, Math.min(off + CHUNK, bytes.length));
        await sendCommand(CMD.UPLOAD_CHUNK, slice, 12000);
        setStatus(`${t("uploading")} ${fatName}...`, Math.min(1, (off + slice.length) / Math.max(1, bytes.length)));
      }
      await sendCommand(CMD.UPLOAD_END, new Uint8Array(0), 8000);
    } finally {
      busy = false;
      updateConnectionUI();
    }
  }

  async function handleFiles(fileList, defaultDir) {
    if (!port) return;
    for (const file of Array.from(fileList)) {
      const ext = file.name.split(".").pop().toLowerCase();
      if (ext === "png" || ext === "ico" || ext === "jpg" || ext === "jpeg" || ext === "webp") {
        const ico = await convertImageToRgb565(file);
        await uploadBuffer(0, sanitizeFat83(file.name, "ICO"), ico);
      } else if (ext === "md") {
        const buf = new Uint8Array(await file.arrayBuffer());
        await uploadBuffer(1, sanitizeFat83(file.name, "MD"), buf);
      } else {
        const buf = new Uint8Array(await file.arrayBuffer());
        await uploadBuffer(defaultDir, sanitizeFat83(file.name), buf);
      }
    }
    await refreshAll();
  }

  async function captureScreenshot() {
    if (!port || busy) return;
    busy = true;
    updateConnectionUI();
    setStatus(t("screenshot"), null);
    try {
      rxQueue = new Uint8Array(0);
      const frame = new Uint8Array([0x4f, 0x4d, 0x4e, 0x49, CMD.SCREENSHOT, 0, 0]);
      await writer.write(frame);
      const deadline = Date.now() + 12000;
      let totalLen = null;
      let hdrEnd = 0;
      while (true) {
        if (totalLen === null) {
          const idx = findMagic(rxQueue, 0x81);
          if (idx >= 0 && rxQueue.length >= idx + 9) {
            totalLen =
              rxQueue[idx + 5] |
              (rxQueue[idx + 6] << 8) |
              (rxQueue[idx + 7] << 16) |
              (rxQueue[idx + 8] << 24);
            hdrEnd = idx + 9;
          }
        }
        if (totalLen !== null && rxQueue.length >= hdrEnd + totalLen) {
          const rle = rxQueue.slice(hdrEnd, hdrEnd + totalLen);
          const canvas = $("shotCanvas");
          const ctx = canvas.getContext("2d");
          const img = ctx.createImageData(410, 502);
          let px = 0;
          for (let i = 0; i < rle.length; i += 3) {
            const cnt = rle[i];
            const v = (rle[i + 1] << 8) | rle[i + 2];
            const r = Math.round(((v >> 11) & 0x1f) * 255 / 31);
            const g = Math.round(((v >> 5) & 0x3f) * 255 / 63);
            const b = Math.round((v & 0x1f) * 255 / 31);
            for (let k = 0; k < cnt && px < 410 * 502; k++, px++) {
              const o = px * 4;
              img.data[o] = r;
              img.data[o + 1] = g;
              img.data[o + 2] = b;
              img.data[o + 3] = 255;
            }
          }
          ctx.putImageData(img, 0, 0);
          $("shotDownload").href = canvas.toDataURL("image/png");
          $("shotModal").classList.remove("hidden");
          setStatus("", null);
          break;
        }
        await readMore(deadline);
      }
    } catch (err) {
      setStatus(err.message, null);
    } finally {
      busy = false;
      updateConnectionUI();
    }
  }

  function renderGitHubList() {
    const ul = $("ghList");
    ul.innerHTML = "";
    for (const r of ghRepos) {
      const li = document.createElement("li");
      li.className = "item-row";
      const info = document.createElement("div");
      info.className = "item-info";
      const nm = document.createElement("span");
      nm.className = "item-name";
      nm.textContent = r.slug;
      const sub = document.createElement("span");
      sub.className = "item-sub";
      sub.textContent = `${r.fat}${r.tag ? ` | ${r.tag} (${Math.round(r.size / 1024)} KB)` : ""}`;
      info.append(nm, sub);
      const acts = document.createElement("div");
      acts.className = "card-actions";
      if (r.binUrl) {
        const inst = document.createElement("button");
        inst.className = "btn btn-primary";
        inst.type = "button";
        inst.textContent = t("install");
        inst.disabled = !port || busy;
        inst.addEventListener("click", async () => {
          setStatus(`Downloading ${r.tag}...`, 0.1);
          const resp = await fetch(r.binUrl);
          const bytes = new Uint8Array(await resp.arrayBuffer());
          await uploadBuffer(0, r.fat, bytes);
          await refreshAll();
        });
        acts.append(inst);
      }
      const rm = document.createElement("button");
      rm.className = "btn btn-ghost";
      rm.type = "button";
      rm.textContent = "x";
      rm.addEventListener("click", () => {
        ghRepos = ghRepos.filter((x) => x.slug !== r.slug);
        saveRepos();
        renderGitHubList();
      });
      acts.append(rm);
      li.append(info, acts);
      ul.append(li);
    }
  }

  async function checkGitHub() {
    for (const r of ghRepos) {
      try {
        const resp = await fetch(`https://api.github.com/repos/${r.slug}/releases/latest`);
        if (!resp.ok) continue;
        const data = await resp.json();
        const bin = (data.assets || []).find((a) => a.name.toLowerCase().endsWith(".bin") && a.size < 14 * 1024 * 1024);
        r.tag = data.tag_name || null;
        r.binUrl = bin ? bin.browser_download_url : null;
        r.size = bin ? bin.size : 0;
      } catch (_) {}
    }
    saveRepos();
    renderGitHubList();
  }

  function wireDropzone(el, dirCode) {
    el.addEventListener("dragover", (e) => {
      e.preventDefault();
      el.classList.add("dragover");
    });
    el.addEventListener("dragleave", () => el.classList.remove("dragover"));
    el.addEventListener("drop", (e) => {
      e.preventDefault();
      el.classList.remove("dragover");
      if (e.dataTransfer && e.dataTransfer.files.length) handleFiles(e.dataTransfer.files, dirCode);
    });
  }

  window.addEventListener("DOMContentLoaded", () => {
    if (!("serial" in navigator)) {
      $("browserWarning").classList.remove("hidden");
      $("connectBtn").disabled = true;
    }
    $("langBtn").addEventListener("click", () => {
      lang = lang === "fr" ? "en" : "fr";
      applyI18n();
    });
    $("connectBtn").addEventListener("click", connectToggle);
    $("refreshBtn").addEventListener("click", refreshAll);
    $("shotBtn").addEventListener("click", captureScreenshot);
    $("shotClose").addEventListener("click", () => $("shotModal").classList.add("hidden"));
    $("syncTimeBtn").addEventListener("click", async () => {
      const d = new Date();
      const pl = new Uint8Array([
        Math.max(0, d.getFullYear() - 2000),
        d.getMonth() + 1,
        d.getDate(),
        d.getHours(),
        d.getMinutes(),
        d.getSeconds(),
      ]);
      await sendCommand(CMD.SYNC_TIME, pl);
      setStatus(t("synced"), null);
    });
    $("appFileInput").addEventListener("change", (e) => handleFiles(e.target.files, 0));
    $("vaultFileInput").addEventListener("change", (e) => handleFiles(e.target.files, 1));
    $("sdFileInput").addEventListener("change", async (e) => {
      if (!port) return;
      const dirCode = parseInt($("sdDirSelect").value, 10);
      const targetDir = Number.isNaN(dirCode) ? 3 : dirCode;
      for (const file of Array.from(e.target.files)) {
        const ext = file.name.split(".").pop().toLowerCase();
        if ((targetDir === 0 || targetDir === 2) && (ext === "png" || ext === "ico" || ext === "jpg" || ext === "jpeg" || ext === "webp")) {
          const ico = await convertImageToRgb565(file);
          await uploadBuffer(targetDir, sanitizeFat83(file.name, "ICO"), ico);
        } else {
          const buf = new Uint8Array(await file.arrayBuffer());
          await uploadBuffer(targetDir, sanitizeFat83(file.name), buf);
        }
      }
      await refreshAll();
    });
    $("sdDirSelect").addEventListener("change", refreshAll);
    wireDropzone($("dropApps"), 0);
    wireDropzone($("dropVault"), 1);
    const dropSd = $("dropSd");
    dropSd.addEventListener("dragover", (e) => { e.preventDefault(); dropSd.classList.add("dragover"); });
    dropSd.addEventListener("dragleave", () => dropSd.classList.remove("dragover"));
    dropSd.addEventListener("drop", async (e) => {
      e.preventDefault();
      dropSd.classList.remove("dragover");
      if (!port || !e.dataTransfer || !e.dataTransfer.files.length) return;
      const dirCode = parseInt($("sdDirSelect").value, 10);
      const targetDir = Number.isNaN(dirCode) ? 3 : dirCode;
      for (const file of Array.from(e.dataTransfer.files)) {
        const ext = file.name.split(".").pop().toLowerCase();
        if ((targetDir === 0 || targetDir === 2) && (ext === "png" || ext === "ico" || ext === "jpg" || ext === "jpeg" || ext === "webp")) {
          const ico = await convertImageToRgb565(file);
          await uploadBuffer(targetDir, sanitizeFat83(file.name, "ICO"), ico);
        } else {
          const buf = new Uint8Array(await file.arrayBuffer());
          await uploadBuffer(targetDir, sanitizeFat83(file.name), buf);
        }
      }
      await refreshAll();
    });
    $("checkGhBtn").addEventListener("click", checkGitHub);
    $("addGhBtn").addEventListener("click", () => {
      const raw = $("ghInput").value.trim().replace(/^https?:\/\/github\.com\//i, "").replace(/\.git$/, "");
      const parts = raw.split("/").filter(Boolean);
      if (parts.length < 2) return;
      const slug = `${parts[0]}/${parts[1]}`;
      if (!ghRepos.some((x) => x.slug.toLowerCase() === slug.toLowerCase())) {
        ghRepos.push({ slug, fat: sanitizeFat83(parts[1], "BIN"), tag: null, binUrl: null, size: 0 });
        saveRepos();
        $("ghInput").value = "";
        renderGitHubList();
        checkGitHub();
      }
    });
    applyI18n();
  });
})();
