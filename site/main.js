document.documentElement.classList.add('js');

document.addEventListener('DOMContentLoaded', function () {
  // Wrap each H1 word in a masked span for the reveal. The words stay in the accessibility tree.
  var h1 = document.querySelector('h1');
  if (h1) {
    var text = h1.textContent.trim();
    h1.textContent = '';
    text.split(/\s+/).forEach(function (word, i) {
      var w = document.createElement('span');
      w.className = 'w';
      var s = document.createElement('span');
      s.style.setProperty('--i', i);
      s.textContent = word;
      w.appendChild(s);
      h1.appendChild(w);
      if (i < text.split(/\s+/).length - 1) h1.appendChild(document.createTextNode(' '));
    });
  }

  // Tab viewer.
  var stage = document.getElementById('stage');
  var tabs = Array.prototype.slice.call(document.querySelectorAll('.tab'));
  var shots = Array.prototype.slice.call(stage.querySelectorAll('.shot'));
  var current = 0;

  function select(next, focus) {
    if (next === current) { if (focus) tabs[next].focus(); return; }
    stage.setAttribute('data-dir', next > current ? 'next' : 'back');
    stage.setAttribute('data-turned', '');
    shots.forEach(function (s, i) {
      if (i === next) s.setAttribute('data-state', 'on');
      else if (i === current) s.setAttribute('data-state', 'off');
      else s.removeAttribute('data-state');
    });
    tabs.forEach(function (t, i) {
      var on = i === next;
      t.setAttribute('aria-selected', on ? 'true' : 'false');
      t.tabIndex = on ? 0 : -1;
    });
    stage.setAttribute('aria-labelledby', 'tab-' + next);
    var label = tabs[next].firstElementChild;
    label.classList.remove('swap');
    void label.offsetWidth;
    label.classList.add('swap');
    current = next;
    if (focus) tabs[next].focus();
  }

  tabs.forEach(function (t, i) {
    t.addEventListener('click', function () { select(i, false); });
    t.addEventListener('keydown', function (e) {
      var n = tabs.length, to = null;
      if (e.key === 'ArrowRight') to = (i + 1) % n;
      else if (e.key === 'ArrowLeft') to = (i - 1 + n) % n;
      else if (e.key === 'Home') to = 0;
      else if (e.key === 'End') to = n - 1;
      if (to !== null) { e.preventDefault(); select(to, true); }
    });
  });

  var reduceMq = window.matchMedia('(prefers-reduced-motion: reduce)');
  var reduce = reduceMq.matches;
  var viewer = document.getElementById('viewer');
  var tablist = viewer.querySelector('.tabs');

  // 9. Tab autoplay. The CSS bar animation (6 s) drives timing: animationend advances the tab.
  // Plays one full cycle through all tabs, then stops. Any user interaction stops it for good.
  if (!reduce && 'IntersectionObserver' in window) {
    var autoOn = true, hovered = false, focused = false, seen = false, advances = 0;
    var syncAuto = function () {
      if (!autoOn) return;
      if (hovered || focused || !seen || document.hidden) viewer.setAttribute('data-paused', '');
      else viewer.removeAttribute('data-paused');
    };
    var stopAuto = function () { autoOn = false; viewer.removeAttribute('data-auto'); viewer.removeAttribute('data-paused'); };
    viewer.setAttribute('data-auto', '');
    viewer.setAttribute('data-paused', '');
    new IntersectionObserver(function (en) { seen = en[0].isIntersecting; syncAuto(); }, { threshold: 0.35 }).observe(viewer);
    document.addEventListener('visibilitychange', syncAuto);
    viewer.addEventListener('pointerenter', function (e) { if (e.pointerType === 'mouse') { hovered = true; syncAuto(); } });
    viewer.addEventListener('pointerleave', function () { hovered = false; syncAuto(); });
    viewer.addEventListener('focusin', function () { focused = true; syncAuto(); });
    viewer.addEventListener('focusout', function (e) { focused = viewer.contains(e.relatedTarget); syncAuto(); });
    ['click', 'pointerdown', 'keydown', 'focusin', 'wheel', 'touchstart'].forEach(function (type) {
      viewer.addEventListener(type, stopAuto, { passive: true });
    });
    tablist.addEventListener('animationend', function (e) {
      if (!autoOn || e.animationName !== 'tab-bar') return;
      advances++;
      if (advances >= tabs.length) stopAuto(); // last tab of the first cycle
      var n = (current + 1) % tabs.length;
      select(n, false);
      // Keep the active tab visible in the scrollable tab row on narrow screens.
      tablist.scrollTo({ left: tabs[n].offsetLeft - (tablist.clientWidth - tabs[n].offsetWidth) / 2, behavior: 'smooth' });
    });
  }

  // 7. FAQ open and close. Height and opacity on the .ans wrapper, then drop [open] after a close.
  Array.prototype.forEach.call(document.querySelectorAll('.faq details'), function (d) {
    var ans = d.querySelector('.ans'), anim = null, closing = false;
    d.firstElementChild.addEventListener('click', function (e) {
      if (reduceMq.matches || !ans.animate) return; // native toggle, instant
      e.preventDefault();
      var opening = !d.open || closing;
      var h0 = ans.offsetHeight;
      var o0 = anim ? parseFloat(getComputedStyle(ans).opacity) : (opening ? 0 : 1);
      if (anim) anim.cancel();
      closing = !opening;
      if (opening) { d.open = true; d.removeAttribute('data-closing'); } else d.setAttribute('data-closing', '');
      var h1 = opening ? ans.scrollHeight : 0;
      ans.style.overflow = 'hidden';
      var a = anim = ans.animate(
        [{ height: h0 + 'px', opacity: o0 }, { height: h1 + 'px', opacity: opening ? 1 : 0 }],
        { duration: 250, easing: 'cubic-bezier(.25,1,.5,1)' }
      );
      a.onfinish = function () {
        anim = null;
        ans.style.overflow = '';
        if (!opening) { d.open = false; d.removeAttribute('data-closing'); closing = false; }
      };
    });
  });

  // Scroll-driven values: hero --p, nav --page-p and .is-scrolled, screens --sp.
  var workP = document.querySelector('.work-p');
  var sun = document.querySelector('.hero-sun');
  var nav = document.querySelector('.nav');
  var screens = document.getElementById('screens');
  var pair = screens.querySelector('.pair');
  var lastP = -1, lastPage = '', scrolled = false;
  function clamp(v, lo, hi) { return Math.min(hi, Math.max(lo, v)); }
  function update() {
    var y = window.scrollY, vh = window.innerHeight;
    var p = clamp(y / (vh * 0.6), 0, 1);
    if (p !== lastP) { lastP = p; workP.style.setProperty('--p', p); sun.style.setProperty('--p', p); }
    var max = document.documentElement.scrollHeight - vh;
    var pg = (max > 0 ? clamp(y / max, 0, 1) : 0).toFixed(4);
    if (pg !== lastPage) { lastPage = pg; nav.style.setProperty('--page-p', pg); }
    var on = y > 40;
    if (on !== scrolled) { scrolled = on; nav.classList.toggle('is-scrolled', on); }
    var r = screens.getBoundingClientRect();
    if (r.bottom > -200 && r.top < vh + 200) {
      pair.style.setProperty('--sp', clamp((vh / 2 - (r.top + r.height / 2)) / (vh / 2 + r.height / 2), -1, 1).toFixed(3));
    }
  }

  // Lenis smooth scroll: fine pointers only, never with reduced motion.
  var lenis = null;
  if (window.Lenis && !reduce && window.matchMedia('(pointer: fine)').matches) {
    lenis = new Lenis({ duration: 1.1, easing: function (t) { return Math.min(1, 1.001 - Math.pow(2, -10 * t)); }, anchors: false });
    var raf = function (t) { lenis.raf(t); requestAnimationFrame(raf); };
    requestAnimationFrame(raf);
    lenis.on('scroll', update);
    Array.prototype.forEach.call(document.querySelectorAll('a[href^="#"]'), function (a) {
      var id = a.getAttribute('href');
      if (id.length < 2 || a.classList.contains('skip')) return;
      a.addEventListener('click', function (e) {
        var t = document.querySelector(id);
        if (!t) return;
        e.preventDefault();
        lenis.scrollTo(t, { offset: -90 });
      });
    });
  } else {
    var ticking = false;
    window.addEventListener('scroll', function () {
      if (ticking) return;
      ticking = true;
      requestAnimationFrame(function () { ticking = false; update(); });
    }, { passive: true });
  }
  window.addEventListener('resize', update);
  update();

  // Scroll-in rise, once, with a 70 ms stagger among siblings.
  var rise = Array.prototype.slice.call(document.querySelectorAll('.rise'));
  rise.forEach(function (el) {
    // After the slow entrance, switch to the short hover transition timing.
    el.addEventListener('transitionend', function (e) { if (e.target === el && e.propertyName === 'transform') el.classList.add('settled'); });
    var sibs = Array.prototype.filter.call(el.parentNode.children, function (c) { return c.classList.contains('rise'); });
    el.style.setProperty('--n', Math.min(sibs.indexOf(el), 6));
  });
  if ('IntersectionObserver' in window) {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) {
        if (en.isIntersecting) { en.target.classList.add('in'); io.unobserve(en.target); }
      });
    }, { threshold: 0.12, rootMargin: '0px 0px -6% 0px' });
    rise.forEach(function (el) { io.observe(el); });

    var foot = document.querySelector('.foot');
    new IntersectionObserver(function (entries) {
      entries.forEach(function (en) {
        if (en.isIntersecting) { foot.setAttribute('data-awake', ''); foot.setAttribute('data-wm', ''); }
        else foot.removeAttribute('data-awake');
      });
    }).observe(foot);
  } else {
    rise.forEach(function (el) { el.classList.add('in'); });
  }
});

document.addEventListener('DOMContentLoaded', function () {
  // Download button. The browser starts the real download; the fill is a short visual cue, not byte progress.
  // Reduced motion: the done state waits 300 ms so the Starting text shows.
  var b = document.getElementById('dl');
  if (!b) return;
  var f = b.querySelector('.dl-fill'), live = document.getElementById('dl-live');
  var calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
  function set(p) { f.style.clipPath = 'inset(0 ' + (1 - p) * 100 + '% 0 0)'; }
  b.addEventListener('click', function (e) {
    if (b.dataset.state !== 'idle') { e.preventDefault(); return; }
    b.dataset.state = 'busy'; live.textContent = 'Download starting';
    [[0, .3], [400, .6], [800, .85], [1300, 1]].forEach(function (s) { setTimeout(function () { set(s[1]); }, calm ? 0 : s[0]); });
    setTimeout(function () { b.dataset.state = 'done'; live.textContent = 'Download started'; }, calm ? 300 : 1700);
    setTimeout(function () { f.style.opacity = 0; b.dataset.state = 'idle'; setTimeout(function () { f.style.transition = 'none'; set(0); f.style.opacity = ''; f.offsetWidth; f.style.transition = ''; }, 200); }, calm ? 1800 : 3500);
  });
});
