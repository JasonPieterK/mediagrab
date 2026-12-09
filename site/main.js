document.documentElement.classList.add('js');

document.addEventListener('DOMContentLoaded', function () {
  // Wrap each H1 word in a masked span. Text stays readable for screen readers.
  var h1 = document.querySelector('h1');
  if (h1) {
    var text = h1.textContent.trim();
    h1.setAttribute('aria-label', text);
    h1.textContent = '';
    text.split(/\s+/).forEach(function (word, i) {
      var w = document.createElement('span');
      w.className = 'w';
      w.setAttribute('aria-hidden', 'true');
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

  // Scroll-in rise, once, with a 70 ms stagger among siblings.
  var rise = Array.prototype.slice.call(document.querySelectorAll('.rise'));
  rise.forEach(function (el) {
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
        if (en.isIntersecting) foot.setAttribute('data-awake', '');
        else foot.removeAttribute('data-awake');
      });
    }).observe(foot);
  } else {
    rise.forEach(function (el) { el.classList.add('in'); });
  }
});
