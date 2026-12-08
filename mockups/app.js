/* mediagrab mockups: theme, screen transitions, and small interactions. */
(() => {
  const root = document.documentElement;
  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const $ = (s, c = document) => c.querySelector(s);
  const $$ = (s, c = document) => [...c.querySelectorAll(s)];

  /* theme: ?theme=dark|light, then saved choice, then OS */
  const q = new URLSearchParams(location.search).get("theme");
  const setTheme = (t, anim) => {
    if (anim) { root.classList.add("theming"); setTimeout(() => root.classList.remove("theming"), 300); }
    root.dataset.theme = t; localStorage.setItem("mg-theme", t);
    $$(".theme-btn").forEach(b => b.setAttribute("aria-label", t === "dark" ? "Switch to light theme" : "Switch to dark theme"));
  };
  setTheme(q || localStorage.getItem("mg-theme") || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"), false);
  $$(".theme-btn").forEach(b => b.onclick = () => setTheme(root.dataset.theme === "dark" ? "light" : "dark", true));

  /* nav indicator slides from the previous screen to this one */
  const ind = $(".nav-ind"), on = $(".nav a.on");
  if (ind && on) {
    const to = on.offsetTop, from = +(sessionStorage.getItem("mg-nav") ?? to);
    ind.style.transition = "none"; ind.style.transform = `translateY(${from}px)`;
    ind.getBoundingClientRect();
    ind.style.transition = ""; ind.style.transform = `translateY(${to}px)`;
    sessionStorage.setItem("mg-nav", to);
  }
  /* exit fade, then navigate */
  $$(".nav a").forEach(a => a.addEventListener("click", e => {
    if (a.classList.contains("on") || e.metaKey || e.ctrlKey) return;
    e.preventDefault(); document.body.classList.add("leaving");
    setTimeout(() => (location.href = a.href), reduce ? 90 : 150);
  }));

  /* stagger index */
  $$("[data-stagger]").forEach(p => [...p.children].forEach((c, i) => c.style.setProperty("--i", Math.min(i, 9))));

  /* chips: single or multi select */
  $$("[data-single]").forEach(g => g.addEventListener("click", e => {
    const c = e.target.closest(".chip"); if (!c) return;
    $$(".chip", g).forEach(x => x.classList.toggle("on", x === c));
    $$(".chip", g).forEach(x => x.setAttribute("aria-pressed", x === c));
  }));
  $$("[data-multi]").forEach(g => g.addEventListener("click", e => {
    const c = e.target.closest(".chip"); if (c) c.classList.toggle("on");
  }));

  /* segmented control with sliding thumb */
  $$(".seg").forEach(s => {
    const bs = $$("button", s), th = $(".thumb", s);
    const place = (i, anim) => {
      th.style.width = `calc((100% - 4px) / ${bs.length})`;
      if (!anim) th.style.transition = "none";
      th.style.transform = `translateX(${i * 100}%)`;
      th.getBoundingClientRect(); th.style.transition = "";
      bs.forEach((b, j) => b.classList.toggle("on", i === j));
    };
    place(Math.max(0, bs.findIndex(b => b.classList.contains("on"))), false);
    bs.forEach((b, i) => b.onclick = () => place(i, true));
  });

  /* toggles */
  $$(".tg").forEach(t => t.onclick = () => t.setAttribute("aria-checked", t.getAttribute("aria-checked") !== "true"));

  /* stepper */
  $$(".stepper").forEach(s => {
    const o = $("output", s), bs = $$("button", s);
    bs[0].onclick = () => o.textContent = Math.max(1, +o.textContent - 1);
    bs[1].onclick = () => o.textContent = Math.min(8, +o.textContent + 1);
  });

  /* toast */
  const toast = (msg) => {
    const t = $(".toast"); if (!t) return;
    $(".toast span").textContent = msg; t.classList.add("show");
    clearTimeout(t._t); t._t = setTimeout(() => t.classList.remove("show"), 2600);
  };
  $$("[data-toast]").forEach(b => b.addEventListener("click", () => toast(b.dataset.toast)));

  /* remove with collapse */
  const collapse = (el) => { el.classList.add("collapsed"); setTimeout(() => el.remove(), 320); };
  $$("[data-remove]").forEach(b => b.onclick = () => collapse(b.closest(".rw")));
  $$("[data-spin]").forEach(b => b.addEventListener("click", () => {
    b.classList.remove("spin"); b.getBoundingClientRect(); b.classList.add("spin");
  }));
  $$("[data-flash]").forEach(b => b.addEventListener("click", () => {
    const li = b.closest(".li"); li.classList.remove("flash"); li.getBoundingClientRect(); li.classList.add("flash");
  }));

  /* count-up numbers */
  $$("[data-count]").forEach(el => {
    const end = +el.dataset.count, dec = +(el.dataset.dec || 0), t0 = performance.now(), d = 700;
    const fmt = v => v.toLocaleString("en-US", { minimumFractionDigits: dec, maximumFractionDigits: dec });
    if (reduce) { el.textContent = fmt(end); return; }
    const tick = now => {
      const k = Math.min(1, (now - t0) / d), e = 1 - Math.pow(1 - k, 3);
      el.textContent = fmt(end * e); if (k < 1) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });

  /* add to queue (home) */
  const add = $("[data-add]");
  if (add) add.onclick = () => {
    const list = $("#queue"), ta = $("textarea");
    const url = ta.value.trim().split("\n")[0] || "youtube.com/watch?v=dQw4w9WgXcQ";
    const fmt = $("[data-single] .chip.on")?.textContent.trim() || "MP3";
    const li = document.createElement("div");
    li.className = "rw collapsed";
    li.innerHTML = `<div class="rw-in"><div class="li"><div class="thumb-i"><svg class="i"><use href="#ph-link"/></svg></div>
      <div class="tx"><b>${url.replace(/^https?:\/\//, "")}</b><span class="sub">${fmt} - waiting for title</span></div>
      <span class="pill gray">Queued</span></div></div>`;
    list.prepend(li); li.getBoundingClientRect(); requestAnimationFrame(() => li.classList.remove("collapsed"));
    ta.value = ""; toast(`Added to queue as ${fmt}`);
  };

  /* progress simulation */
  const jobs = $$("[data-job]");
  const setP = (j, p) => { $(".fill", j).style.setProperty("--p", p / 100); const o = $(".pct", j); if (o) o.textContent = Math.round(p) + "%"; };
  jobs.forEach(j => { j._p = +j.dataset.p; setP(j, j._p); });
  const finish = (j) => {
    j.classList.add("done"); j.classList.remove("paused");
    $(".pill", j).className = "pill green"; $(".pill", j).textContent = "Done";
    $$(".ctl", j).forEach(c => c.hidden = true);
    const sp = $(".speed", j); if (sp) sp.textContent = "Saved";
    toast(`Finished: ${$("b", j).textContent}`);
  };
  jobs.forEach(j => {
    if (j.classList.contains("done")) j.classList.add("static");
    const pp = $("[data-pause]", j);
    if (pp) pp.onclick = () => {
      const p = j.classList.toggle("paused");
      pp.innerHTML = `<svg class="i"><use href="#ph-${p ? "play" : "pause"}"/></svg>`;
      pp.setAttribute("aria-label", p ? "Resume" : "Pause");
      const pl = $(".pill", j); pl.className = "pill " + (p ? "gray" : "blue"); pl.textContent = p ? "Paused" : "Downloading";
    };
    const cx = $("[data-cancel]", j); if (cx) cx.onclick = () => collapse(j.closest(".rw"));
  });
  if (jobs.length) setInterval(() => jobs.forEach(j => {
    if (j.classList.contains("paused") || j.classList.contains("done") || j.classList.contains("err") || j.dataset.p === "0") return;
    j._p = Math.min(100, j._p + 2 + Math.random() * 5); setP(j, j._p);
    if (j._p >= 100) finish(j);
  }), 800);
  $$("[data-start]").forEach(b => b.onclick = () => {
    const j = b.closest("[data-job]"); j.dataset.p = "1"; j._p = 1; j.classList.remove("err");
    const pl = $(".pill", j); pl.className = "pill blue"; pl.textContent = "Downloading"; b.hidden = true; $$(".ctl", j).forEach(c => c.hidden = false);
  });
})();
