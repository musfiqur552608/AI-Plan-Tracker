// Keeps the open page current. Everything also works without this file.
const board = document.getElementById("board");
const HALF_TURN = 251.327; // the dials' length, as in draw.rs
let shown = "";
let dragged = null; // the card being moved while arranging

async function redraw() {
  if (!board || dragged) return;
  const response = await fetch(board.dataset.src).catch(() => null);
  if (!response?.ok) return;
  const page = new DOMParser().parseFromString(await response.text(), "text/html");
  const fresh = page.getElementById("board") ?? page.body;
  if (fresh.innerHTML === shown) return;
  shown = fresh.innerHTML;

  // Whatever the user was typing or had opened stays as it was.
  const focused = document.activeElement?.id;
  const typed = [...board.querySelectorAll("input[id]")].filter((input) => input.value);
  const opened = [...board.querySelectorAll("details[open]")].map((d) => d.parentElement.id);
  board.classList.remove("enter");
  board.replaceChildren(...document.importNode(fresh, true).childNodes);
  for (const input of typed) {
    const same = document.getElementById(input.id);
    if (same) same.value = input.value;
  }
  for (const id of opened) document.querySelector(`#${id} > details`)?.setAttribute("open", "");
  if (focused) document.getElementById(focused)?.focus();
}

function showSpeed({ stage, value, done }) {
  const figure = document.querySelector(`[data-live="${stage}"]`);
  if (figure) figure.textContent = value.toFixed(1);
  const dial = document.querySelector(`[data-dial="${stage}"]`);
  // Faster than the dial reaches: it gets a longer scale.
  if (dial && value > dial.dataset.end) dial.dataset.end = [50, 100, 200, 500, 1000, 2500].find((end) => end >= value) ?? value;
  if (dial) dial.setAttribute("stroke-dasharray", `${Math.min(value / dial.dataset.end, 1) * HALF_TURN} 600`);
  const bar = document.getElementById("speed-done");
  if (bar) bar.value = done;
}

// A browser allows six connections to one site and keeps pages you have left in memory,
// so only a page that can be seen holds one. Without this the seventh page would never load.
let events;
function listen(event) {
  const visible = event.type !== "pagehide" && !document.hidden;
  if (visible && !events) {
    events = new EventSource("/events");
    events.onmessage = (message) => {
      const news = JSON.parse(message.data);
      if (news.kind === "speed") showSpeed(news);
      else redraw();
    };
    // While it was away, asleep or restarting, the page may have missed something.
    events.onopen = redraw;
  } else if (!visible) {
    events?.close();
    events = undefined;
  }
}

if (board) {
  for (const moment of ["pageshow", "pagehide"]) addEventListener(moment, listen);
  document.addEventListener("visibilitychange", listen);
  // "2 minutes ago" has to move even when nothing new arrives.
  setInterval(() => document.hidden || redraw(), 60_000);
}

document.addEventListener("submit", (event) => {
  const form = event.target;
  const button = event.submitter ?? form.querySelector("button[type=submit]");
  if (button?.getAttribute("aria-disabled") === "true") {
    event.preventDefault();
  } else if ("quiet" in form.dataset) {
    event.preventDefault();
    // The page redraws when the server says something changed.
    const body = new URLSearchParams(new FormData(form, event.submitter));
    fetch(form.action, { method: "POST", body, redirect: "manual" });
  } else if (form.dataset.busy) {
    button.textContent = form.dataset.busy;
    button.setAttribute("aria-disabled", "true");
  }
});

// The readout under the pointer or the keyboard, for every chart, including ones drawn again by
// redraw(). The numbers come from data-points; text goes in with textContent only.
const charts = new WeakMap();
function chartAt(target) {
  const svg = target instanceof Element ? target.closest("svg.chart[data-points]") : null;
  if (!svg) return null;
  if (!charts.has(svg)) {
    const data = JSON.parse(svg.dataset.points);
    charts.set(svg, { svg, data, box: svg.parentElement.querySelector(".readout"), rule: svg.querySelector(".rule"), at: data.stops.length - 1 });
  }
  return charts.get(svg);
}

function read(chart, index) {
  const { svg, data, box, rule } = chart;
  if (!data.stops.length || !box || !rule) return;
  chart.at = Math.max(0, Math.min(data.stops.length - 1, index));
  const [t, label] = data.stops[chart.at];
  const x = data.x0 + ((t - data.from) / ((data.to - data.from) || 1)) * (data.x1 - data.x0);
  rule.setAttribute("x1", x);
  rule.setAttribute("x2", x);
  svg.classList.add("reading");
  const title = document.createElement("p");
  title.textContent = label;
  const list = document.createElement("ul");
  for (const s of data.series) {
    const near = s.points.reduce((best, p) => (Math.abs(p[0] - t) < Math.abs(best[0] - t) ? p : best), s.points[0]);
    if (!near || Math.abs(near[0] - t) > data.snap) continue;
    const row = document.createElement("li");
    const key = document.createElement("span");
    key.className = `key ${s.key}`;
    const name = document.createElement("span");
    name.textContent = s.name;
    const value = document.createElement("b");
    value.textContent = data.unit === "%" ? `${Math.floor(near[1])}%` : `${near[1].toFixed(1)}${data.unit}`;
    row.append(key, name, value);
    list.append(row);
  }
  box.replaceChildren(title, list);
  box.classList.add("shown");
  const width = svg.getBoundingClientRect().width;
  const px = (x / data.width) * width;
  box.style.left = `${px + box.offsetWidth + 16 > width ? Math.max(0, px - box.offsetWidth - 12) : px + 12}px`;
}

function stopReading(chart) {
  chart.svg.classList.remove("reading");
  chart.box?.classList.remove("shown");
}

document.addEventListener("pointermove", (event) => {
  const chart = chartAt(event.target);
  if (!chart) return;
  const { svg, data } = chart;
  const rect = svg.getBoundingClientRect();
  const x = ((event.clientX - rect.left) / rect.width) * data.width;
  const t = data.from + ((x - data.x0) / (data.x1 - data.x0)) * (data.to - data.from);
  let best = 0;
  data.stops.forEach(([time], i) => { if (Math.abs(time - t) < Math.abs(data.stops[best][0] - t)) best = i; });
  read(chart, best);
});
document.addEventListener("pointerout", (event) => {
  const chart = chartAt(event.target);
  if (chart && !chart.svg.contains(event.relatedTarget)) stopReading(chart);
});
document.addEventListener("focusin", (event) => {
  const chart = chartAt(event.target);
  if (chart) read(chart, chart.at);
});
document.addEventListener("focusout", (event) => {
  const chart = chartAt(event.target);
  if (chart) stopReading(chart);
});
document.addEventListener("keydown", (event) => {
  const chart = chartAt(event.target);
  if (!chart) return;
  const length = chart.data.stops.length;
  const step = { ArrowLeft: -1, ArrowRight: 1, Home: -length, End: length }[event.key];
  if (step === undefined) return;
  event.preventDefault();
  read(chart, chart.at + step);
});

// Arranging the cards: drop one card on another and it takes that card's place. The buttons on
// each card do the same without a mouse.
document.addEventListener("dragstart", (event) => {
  const card = event.target.closest?.("#board.arranging .plan[data-id]");
  if (!card) return;
  dragged = card;
  card.classList.add("lifted");
  event.dataTransfer.effectAllowed = "move";
  event.dataTransfer.setData("text/plain", card.dataset.id);
});

function dropTarget(event) {
  const card = dragged && event.target.closest?.(".plan[data-id]");
  return card && card !== dragged ? card : null;
}

document.addEventListener("dragover", (event) => {
  const card = dropTarget(event);
  for (const other of document.querySelectorAll(".plan.drop")) if (other !== card) other.classList.remove("drop");
  if (!card) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = "move";
  card.classList.add("drop");
});

document.addEventListener("drop", (event) => {
  const card = dropTarget(event);
  if (!card) return;
  event.preventDefault();
  const ids = [...board.querySelectorAll(".plan[data-id]")].map((c) => c.dataset.id);
  const from = ids.indexOf(dragged.dataset.id);
  const to = ids.indexOf(card.dataset.id);
  ids.splice(to, 0, ...ids.splice(from, 1));
  const body = new URLSearchParams({ ids: ids.join(",") });
  fetch("/order", { method: "POST", body, redirect: "manual" });
});

document.addEventListener("dragend", () => {
  dragged?.classList.remove("lifted");
  for (const card of document.querySelectorAll(".plan.drop")) card.classList.remove("drop");
  dragged = null;
  redraw();
});
