// Local AI monitor · core. DOM helpers, number formats and the keyed list the
// rest of the page is built with. Everything the edge or the machine reports
// is written with textContent and DOM nodes: there is deliberately no way here
// to pass HTML, so a model name can never become markup.
(function () {
  'use strict';

  var DASH = '–';
  var GIB = 1073741824;
  var HISTORY = 120;

  function $(id) {
    return document.getElementById(id);
  }

  function isNum(value) {
    return typeof value === 'number' && isFinite(value);
  }

  function setText(id, text) {
    var element = typeof id === 'string' ? $(id) : id;
    if (!element) {
      return;
    }
    text = text === null || text === undefined ? '' : String(text);
    if (element.textContent !== text) {
      element.textContent = text;
    }
    // A missing figure is drawn quieter than a measured one.
    if (element.classList && element.classList.contains('num')) {
      var empty = text === DASH ? 'true' : 'false';
      if (element.getAttribute('data-empty') !== empty) {
        element.setAttribute('data-empty', empty);
      }
    }
  }

  function setAttr(element, name, value) {
    if (!element) {
      return;
    }
    if (value === null || value === undefined || value === false) {
      if (element.hasAttribute(name)) {
        element.removeAttribute(name);
      }
      return;
    }
    value = String(value);
    if (element.getAttribute(name) !== value) {
      element.setAttribute(name, value);
    }
  }

  function setTone(element, tone) {
    setAttr(typeof element === 'string' ? $(element) : element, 'data-tone', tone || null);
  }

  function show(id, visible) {
    var element = typeof id === 'string' ? $(id) : id;
    if (element && element.hidden === !!visible) {
      element.hidden = !visible;
    }
  }

  // setWidth sets a bar's width through the CSSOM, which the page's style
  // policy allows; a style attribute in markup would be refused.
  function setWidth(element, ratio) {
    if (!element) {
      return;
    }
    var width = isNum(ratio) ? (Math.min(Math.max(ratio, 0), 1) * 100).toFixed(2) + '%' : '0%';
    if (element.style.width !== width) {
      element.style.width = width;
    }
  }

  function setLeft(element, ratio) {
    var left = (Math.min(Math.max(ratio, 0), 1) * 100).toFixed(3) + '%';
    if (element.style.left !== left) {
      element.style.left = left;
    }
  }

  // node builds an element from plain values. Text always goes through
  // textContent.
  function node(tag, options, children) {
    var element = document.createElement(tag);
    options = options || {};
    if (options.className) {
      element.className = options.className;
    }
    if (options.text !== undefined && options.text !== null) {
      element.textContent = String(options.text);
    }
    if (options.title) {
      element.title = options.title;
    }
    if (options.tone) {
      element.setAttribute('data-tone', options.tone);
    }
    if (options.attrs) {
      Object.keys(options.attrs).forEach(function (key) {
        var value = options.attrs[key];
        if (value !== null && value !== undefined && value !== false) {
          element.setAttribute(key, String(value));
        }
      });
    }
    (children || []).forEach(function (child) {
      if (child === null || child === undefined || child === false) {
        return;
      }
      element.appendChild(typeof child === 'string' ? document.createTextNode(child) : child);
    });
    return element;
  }

  function svgIcon(id) {
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('class', 'icon');
    svg.setAttribute('aria-hidden', 'true');
    var use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
    use.setAttribute('href', '#' + id);
    svg.appendChild(use);
    return svg;
  }

  function svgNode(tag, attrs) {
    var element = document.createElementNS('http://www.w3.org/2000/svg', tag);
    Object.keys(attrs || {}).forEach(function (key) {
      element.setAttribute(key, String(attrs[key]));
    });
    return element;
  }

  // keyedList keeps one DOM node per item id. A node is created once and then
  // updated in place, so a number that moves never recreates something the
  // operator could be hovering, focusing or clicking.
  function keyedList(container, items, idOf, create, update) {
    var existing = {};
    Array.prototype.forEach.call(container.children, function (child) {
      var key = child.getAttribute('data-key');
      if (key !== null) {
        existing[key] = child;
      }
    });
    var wanted = {};
    var previous = null;
    items.forEach(function (item, index) {
      var key = String(idOf(item, index));
      wanted[key] = true;
      var element = existing[key];
      if (!element) {
        element = create(item, index);
        element.setAttribute('data-key', key);
      }
      update(element, item, index);
      var expected = previous ? previous.nextSibling : container.firstChild;
      if (expected !== element) {
        container.insertBefore(element, expected);
      }
      previous = element;
    });
    Object.keys(existing).forEach(function (key) {
      if (!wanted[key] && existing[key].parentNode === container) {
        container.removeChild(existing[key]);
      }
    });
  }

  // replaceIfChanged rebuilds a container only when what it shows changed; for
  // passive content where reconciling would buy nothing.
  function replaceIfChanged(container, key, build) {
    if (container.getAttribute('data-render-key') === key) {
      return false;
    }
    container.setAttribute('data-render-key', key);
    var children = build();
    container.replaceChildren.apply(container, children);
    return true;
  }

  function storageGet(key) {
    try {
      return window.localStorage.getItem(key);
    } catch (error) {
      return null;
    }
  }

  function storageSet(key, value) {
    try {
      if (value === null) {
        window.localStorage.removeItem(key);
      } else {
        window.localStorage.setItem(key, value);
      }
    } catch (error) {
      // Storage is a convenience; the page works without it.
    }
  }

  // ------------------------------------------------------------------ format

  var nf0 = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 0 });
  var nf1 = new Intl.NumberFormat('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  var nfCompact = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 1 });

  function int(value) {
    return isNum(value) ? nf0.format(Math.round(value)) : DASH;
  }

  function one(value) {
    return isNum(value) ? nf1.format(value) : DASH;
  }

  function gib(bytes) {
    return isNum(bytes) ? nf1.format(bytes / GIB) : DASH;
  }

  function gibFromMiB(mib) {
    return isNum(mib) ? nf1.format(mib / 1024) : DASH;
  }

  // size writes MiB as MiB below a gibibyte and as GiB above.
  function size(mib) {
    if (!isNum(mib)) {
      return DASH;
    }
    return mib >= 1024 ? nf1.format(mib / 1024) + ' GiB' : nf0.format(mib) + ' MiB';
  }

  function percent(ratio) {
    return isNum(ratio) ? nf0.format(Math.round(ratio * 100)) + '%' : DASH;
  }

  function tokens(value) {
    if (!isNum(value)) {
      return DASH;
    }
    var magnitude = Math.abs(value);
    if (magnitude >= 1e6) {
      return nfCompact.format(value / 1e6) + 'M';
    }
    if (magnitude >= 1e3) {
      return nfCompact.format(value / 1e3) + 'k';
    }
    return nf0.format(value);
  }

  function rate(value) {
    if (!isNum(value)) {
      return DASH;
    }
    return value >= 100 ? nf0.format(value) : nf1.format(value);
  }

  function pad2(value) {
    return value < 10 ? '0' + value : String(value);
  }

  function duration(ms) {
    if (!isNum(ms)) {
      return DASH;
    }
    if (ms < 1000) {
      return nf0.format(Math.round(ms)) + ' ms';
    }
    var seconds = ms / 1000;
    if (seconds < 60) {
      return (seconds < 10 ? nf1.format(seconds) : nf0.format(Math.round(seconds))) + ' s';
    }
    var minutes = Math.floor(seconds / 60);
    if (minutes < 60) {
      return minutes + ' min ' + pad2(Math.floor(seconds % 60)) + ' s';
    }
    return Math.floor(minutes / 60) + ' h ' + pad2(minutes % 60) + ' min';
  }

  function uptime(seconds) {
    if (!isNum(seconds)) {
      return DASH;
    }
    var days = Math.floor(seconds / 86400);
    var hours = Math.floor((seconds % 86400) / 3600);
    var minutes = Math.floor((seconds % 3600) / 60);
    if (days > 0) {
      return days + ' d ' + hours + ' h';
    }
    if (hours > 0) {
      return hours + ' h ' + pad2(minutes) + ' min';
    }
    return Math.max(minutes, 0) + ' min';
  }

  function parseTime(iso) {
    if (!iso) {
      return null;
    }
    var date = new Date(iso);
    return isNaN(date.getTime()) ? null : date;
  }

  function clock(iso) {
    var date = parseTime(iso);
    return date ? date.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit', second: '2-digit' }) : DASH;
  }

  function shortClock(iso) {
    var date = parseTime(iso);
    return date ? date.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' }) : DASH;
  }

  function dateTime(iso) {
    var date = parseTime(iso);
    return date ? date.toLocaleString('pt-BR', { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }) : DASH;
  }

  function ago(iso, now) {
    var date = parseTime(iso);
    if (!date) {
      return DASH;
    }
    var seconds = Math.max(0, Math.round((now - date.getTime()) / 1000));
    if (seconds < 60) {
      return 'há ' + seconds + ' s';
    }
    if (seconds < 3600) {
      return 'há ' + Math.floor(seconds / 60) + ' min';
    }
    return 'há ' + Math.floor(seconds / 3600) + ' h ' + pad2(Math.floor((seconds % 3600) / 60)) + ' min';
  }

  // Disk throughput uses decimal units, as Windows' own tools do.
  function throughput(bytesPerSecond) {
    if (!isNum(bytesPerSecond)) {
      return { value: DASH, unit: 'MB/s' };
    }
    if (bytesPerSecond >= 1e9) {
      return { value: nf1.format(bytesPerSecond / 1e9), unit: 'GB/s' };
    }
    if (bytesPerSecond >= 1e6) {
      return { value: nf1.format(bytesPerSecond / 1e6), unit: 'MB/s' };
    }
    return { value: nf0.format(bytesPerSecond / 1e3), unit: 'KB/s' };
  }

  function energyText(wh) {
    if (!isNum(wh)) {
      return DASH;
    }
    if (wh >= 1000) {
      return nf1.format(wh / 1000) + ' kWh';
    }
    return (wh >= 100 ? nf0.format(wh) : nf1.format(wh)) + ' Wh';
  }

  // lowerFirst lowers only the first letter, so a sentence can continue
  // into "faltam 2,3 GiB de RAM" without turning RAM into ram.
  function lowerFirst(text) {
    text = text === null || text === undefined ? '' : String(text);
    return text ? text.charAt(0).toLowerCase() + text.slice(1) : text;
  }

  function plural(count, singular, many) {
    return count === 1 ? singular : many;
  }

  function shortCommit(commit) {
    return typeof commit === 'string' && commit.length > 0 ? commit.slice(0, 10) : DASH;
  }

  function shortCPU(name) {
    return name ? name.replace(/\s+\d+-Core Processor$/i, '').replace(/\s+Processor$/i, '') : '';
  }

  // ------------------------------------------------------------------ sparkline

  // sparkPaths draws up to HISTORY samples right-aligned, so the newest value
  // is always at the right edge. A null sample breaks the line instead of
  // being drawn as zero.
  function sparkPaths(values, top, length, height) {
    length = length || HISTORY;
    height = height || 32;
    var count = values.length;
    var offset = length - count;
    var line = '';
    var area = '';
    var segment = [];
    function point(entry) {
      return entry[0].toFixed(2) + ' ' + entry[1].toFixed(2);
    }
    function flush() {
      if (segment.length === 0) {
        return;
      }
      var points = segment.map(point);
      line += 'M' + points.join('L');
      if (segment.length === 1) {
        line += 'L' + points[0];
      }
      area += 'M' + segment[0][0].toFixed(2) + ' ' + height + 'L' + points.join('L') +
        'L' + segment[segment.length - 1][0].toFixed(2) + ' ' + height + 'Z';
      segment = [];
    }
    for (var index = 0; index < count; index++) {
      var value = values[index];
      if (!isNum(value)) {
        flush();
        continue;
      }
      var x = ((offset + index) / Math.max(length - 1, 1)) * 100;
      var ratio = top > 0 ? Math.min(Math.max(value / top, 0), 1) : 0;
      segment.push([x, (height - 2) - ratio * (height - 6)]);
    }
    flush();
    return { line: line, area: area };
  }

  function seriesMax(values) {
    var max = 0;
    (values || []).forEach(function (value) {
      if (isNum(value) && value > max) {
        max = value;
      }
    });
    return max;
  }

  function drawSpark(name, values, top) {
    var paths = sparkPaths(values || [], top);
    setAttr($('spark-' + name + '-line'), 'd', paths.line || 'M0 0');
    setAttr($('spark-' + name + '-area'), 'd', paths.area || 'M0 0');
  }

  window.CIA = window.CIA || {};
  window.CIA.core = {
    DASH: DASH, GIB: GIB, HISTORY: HISTORY,
    $: $, isNum: isNum, setText: setText, setAttr: setAttr, setTone: setTone, show: show,
    setWidth: setWidth, setLeft: setLeft, node: node, svgIcon: svgIcon, svgNode: svgNode,
    keyedList: keyedList, replaceIfChanged: replaceIfChanged, storageGet: storageGet, storageSet: storageSet,
    int: int, one: one, gib: gib, gibFromMiB: gibFromMiB, size: size, percent: percent, tokens: tokens,
    rate: rate, duration: duration, uptime: uptime, parseTime: parseTime, clock: clock, shortClock: shortClock,
    dateTime: dateTime, ago: ago, throughput: throughput, energyText: energyText, lowerFirst: lowerFirst, plural: plural,
    shortCommit: shortCommit, shortCPU: shortCPU, sparkPaths: sparkPaths, seriesMax: seriesMax, drawSpark: drawSpark
  };
})();
