"use strict";
// Every address is relative, so the page also works behind a proxy with a sub-path. Text of
// players is only ever set as text, never as HTML.

// Language and theme as chosen in Soul2Web.
const lang = localStorage.getItem("s2w-lang") || (navigator.language.startsWith("de") ? "de" : "en");
const T = TEXTS[lang] || TEXTS.en;
document.documentElement.lang = lang;
if (localStorage.getItem("s2w-theme")) document.documentElement.dataset.theme = localStorage.getItem("s2w-theme");

const $ = (id) => document.getElementById(id);
const fill = (text, values) => text.replace(/\{(\w+)\}/g, (all, name) => (name in values ? values[name] : all));
const when = new Intl.DateTimeFormat(lang, { dateStyle: "medium", timeStyle: "short" });
const state = { list: "online", q: "", page: 1, history: 1, asked: 0 };

/** An element: `el("button", {class: "quiet", onclick}, "Label")`. */
function el(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else if (value !== false && value !== null) node.setAttribute(name, value === true ? "" : value);
  }
  node.append(...children.filter((child) => child !== null && child !== false));
  return node;
}

let toastTimer;
function toast(text, bad = false) {
  const box = $("toast");
  box.textContent = text;
  box.className = bad ? "toast bad" : "toast ok";
  box.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { box.hidden = true; }, bad ? 6000 : 2500);
}

/** Why the server gave nothing, in the page's words; `null` when it did. */
function problem(status, body) {
  if (status === 401) return T.login;
  if (status < 400) return null;
  return T[body && body.code] || T.failed;
}

async function call(path, body) {
  const url = new URL(path, location.href);
  url.searchParams.set("lang", lang);
  try {
    const response = await fetch(url, body && {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    });
    const data = await response.json().catch(() => null);
    return { status: response.status, data, error: problem(response.status, data) };
  } catch {
    return { status: 0, data: null, error: T.failed };
  }
}

/** Shows a whole-page message instead of the lists, such as for somebody not in the game. */
function notice(text, title, retry) {
  $("notice").replaceChildren(...(text ? [el("h2", {}, title), el("p", {}, text),
    retry ? el("button", { class: "quiet", onclick: retry }, T.retry) : null].filter(Boolean) : []));
  $("notice").hidden = !text;
  if (text) {
    $("settings").hidden = true;
    $("list-view").hidden = true;
    $("player-view").hidden = true;
  }
}

function blocked(answer) {
  if (answer.status === 401 || (answer.status === 403 && answer.data)) {
    const code = answer.status === 401 ? "login" : answer.data.code === "away" ? "away" : "rights";
    notice(answer.error, T["title_" + code]);
    return true;
  }
  return false;
}

/** An error with nothing to show behind it gets the page, otherwise a toast. */
function failed(answer, retry) {
  if ($("list-view").hidden && $("player-view").hidden) notice(answer.error, T.title_failed, retry);
  else toast(answer.error, true);
}

/** `call`, with a spinner when nothing is shown yet and the answer takes noticeably long. */
async function load(path) {
  const empty = $("list-view").hidden && $("player-view").hidden && $("notice").hidden;
  const waiting = empty && setTimeout(() => { $("loading").hidden = false; }, 400);
  const answer = await call(path);
  clearTimeout(waiting);
  $("loading").hidden = true;
  return answer;
}

function avatar(name) {
  let sum = 0;
  for (const letter of name) sum = (sum + letter.codePointAt(0)) % 6;
  return el("span", { class: "avatar hue" + sum, "aria-hidden": "true" }, name.slice(0, 1).toUpperCase());
}

function badges(player) {
  const list = [];
  if (player.banned) list.push(el("span", { class: "pill bad" }, fill(T.badge_banned, { left: player.banned })));
  if (player.silenced) list.push(el("span", { class: "pill warn" }, fill(T.badge_silenced, { left: player.silenced })));
  if (player.warnings) list.push(el("span", { class: "pill warn" }, fill(T.badge_warnings, { count: player.warnings })));
  return list;
}

function presence(online) {
  return el("span", { class: online ? "presence on" : "presence" }, online ? T.is_online : T.is_offline);
}

function pager(page, pages, turn) {
  if (pages <= 1) return [];
  return [
    el("button", { class: "quiet", disabled: page <= 1, onclick: () => turn(page - 1) }, T.previous),
    el("span", { class: "muted" }, fill(T.page, { page, pages })),
    el("button", { class: "quiet", disabled: page >= pages, onclick: () => turn(page + 1) }, T.next),
  ];
}

// ---- The list ----

function tabs(data) {
  const shown = [["online", true], ["banned", data.banned], ["silenced", data.silenced]];
  $("tabs").replaceChildren(...shown.filter(([, may]) => may).map(([list]) => el("button", {
    type: "button",
    "aria-pressed": String(list === state.list),
    onclick: () => { location.hash = "list=" + list; },
  }, T[list])));
}

function card(player) {
  return el("li", { class: "bare" }, el("button", {
    class: "item player disclosure",
    onclick: () => { location.hash = "player=" + player.uuid; },
  }, avatar(player.name), el("span", { class: "who" }, el("b", {}, player.name), presence(player.online)),
  el("span", { class: "badges" }, ...badges(player))));
}

async function showList() {
  const asked = ++state.asked;
  const query = new URLSearchParams({ list: state.list, q: state.q, page: state.page });
  const answer = await load("api/list?" + query);
  if (asked !== state.asked) return;
  // A list somebody may no longer see: back to the players online, which only need the page.
  if (answer.status === 403 && answer.data?.code === "rights" && state.list !== "online") {
    toast(answer.error, true);
    location.hash = "list=online";
    return;
  }
  if (blocked(answer)) return;
  if (answer.error) return failed(answer, showList);
  const data = answer.data;
  notice("");
  $("player-view").hidden = true;
  $("list-view").hidden = false;
  $("me").textContent = data.me || "";
  $("settings").hidden = !data.settings;
  state.page = data.page;
  tabs(data);
  const empty = state.q ? T.empty_search : T["empty_" + state.list];
  $("players").replaceChildren(...(data.players.length
    ? data.players.map(card)
    : [el("li", { class: "empty" }, empty)]));
  $("pager").replaceChildren(...pager(data.page, data.pages, (page) => { state.page = page; showList(); }),
    el("span", { class: "muted total" }, fill(T.total, { count: data.total })));
}

async function find() {
  const name = $("q").value.trim();
  if (!name) return;
  $("find").disabled = true;
  const answer = await call("api/find?name=" + encodeURIComponent(name));
  $("find").disabled = false;
  if (answer.status === 404) return toast(T.unknown, true);
  if (answer.error) return blocked(answer) || toast(answer.error, true);
  location.hash = "player=" + answer.data.uuid;
}

// ---- One player ----

function chips(name, options) {
  return el("div", { class: "chips" }, ...options.map(([value, label], index) => el("label", { class: "chip" },
    el("input", { type: "radio", name, value, checked: index === 0 }), el("span", {}, label))));
}

function closeDialog() {
  $("dialog").close();
  $("dialog").replaceChildren();
}

/** Sends an action once; `body` is read when the confirm button is pressed. */
async function act(button, path, body) {
  button.disabled = true;
  const answer = await call(path, body);
  closeDialog();
  if (answer.error) {
    if (!blocked(answer)) toast(answer.error, true);
  } else if (answer.data.ok) {
    toast(T.done);
  } else {
    toast(answer.data.error, true);
  }
  if ($("notice").hidden) showPlayer();
}

function openDialog(title, content, confirm, confirmClass, run) {
  const yes = el("button", { type: "button", class: confirmClass, onclick: () => run(yes) }, confirm);
  const dialog = $("dialog");
  dialog.replaceChildren(el("h2", {}, title), ...content, el("div", { class: "buttons" },
    el("button", { type: "button", class: "quiet", autofocus: !content.some((c) => c.matches(".chips")),
      onclick: closeDialog }, T.cancel), yes));
  dialog.showModal();
  return yes;
}

function punishDialog(player, action, reasons) {
  const values = { kind: action.label, player: player.name };
  const timed = action.kind === "ban" || action.kind === "mute" || action.kind === "timeout";
  const content = [];
  if (timed) {
    content.push(el("h3", {}, T.duration));
    content.push(action.durations.length
      ? chips("length", action.durations.map((d) => [d.value, d.label]))
      : el("p", { class: "muted" }, T.no_durations));
    if (action.limit) {
      const text = action.limit.anyone ? T.limit_anyone : T.limit;
      content.push(el("p", { class: "muted small" }, fill(text, { max: action.limit.label })));
    }
  }
  content.push(el("h3", {}, T.reason));
  content.push(chips("reason", reasons.map((r) => [r, r]).concat([["", T.no_reason]])));
  const summary = el("p", { class: "summary" });
  content.push(summary);
  const chosen = (name) => $("dialog").querySelector(`input[name="${name}"]:checked`);
  const describe = () => {
    const reason = chosen("reason").nextSibling.textContent;
    const length = chosen("length");
    summary.textContent = fill(length ? T.summary : T.summary_short,
      { ...values, reason, length: length && length.nextSibling.textContent });
  };
  const yes = openDialog(fill(T.confirm_title, values), content, fill(T.confirm, values), "danger",
    (button) => act(button, "api/punish", {
      uuid: player.uuid,
      kind: action.kind,
      length: chosen("length") ? Number(chosen("length").value) : null,
      reason: chosen("reason").value,
    }));
  yes.disabled = timed && !action.durations.length;
  $("dialog").onchange = describe;
  describe();
}

function liftDialog(player, kind, label, id) {
  const values = { kind: label, player: player.name };
  $("dialog").onchange = null;
  openDialog(fill(T.lift_title, values), [el("p", {}, T.lift_text)], fill(T.lift_confirm, values), "",
    (button) => act(button, "api/lift", { uuid: player.uuid, kind, id: id === undefined ? null : id }));
}

function actionRow(player, action, reasons) {
  const why = action.locked && T["locked_" + action.locked];
  return el("li", { class: "bare" },
    el("button", {
      class: why ? "item danger" : "item danger disclosure",
      disabled: Boolean(why),
      onclick: () => punishDialog(player, action, reasons),
    }, action.label, why ? el("span", { class: "why" }, why) : null));
}

function punishSection(player) {
  const actions = player.actions.map((action) => actionRow(player, action, player.reasons));
  const lifts = player.lifts.map((lift) => el("li", { class: "bare" }, el("button", {
    class: "item lift disclosure",
    onclick: () => liftDialog(player, lift.kind, lift.label),
  }, fill(T.lift_of, { kind: lift.label }))));
  $("punish").replaceChildren(el("h2", { class: "group-title" }, T.punish), actions.length
    ? el("ul", { class: "group" }, ...actions)
    : el("p", { class: "card muted" }, T.no_rights));
  if (lifts.length) {
    $("punish").append(el("h2", { class: "group-title next" }, T.in_force), el("ul", { class: "group" }, ...lifts));
  }
}

function entry(player, item) {
  return el("li", { class: item.active ? "entry active" : "entry" },
    el("div", { class: "head" },
      el("div", { class: "what" }, el("b", {}, "#" + item.id + " " + item.label),
        el("span", { class: item.active ? "pill warn" : "pill" }, item.state)),
      item.lift && el("button", {
        class: "quiet",
        onclick: () => liftDialog(player, item.kind, item.label, item.kind === "warning" ? item.id : null),
      }, T.lift_entry)),
    el("div", { class: "muted small" }, fill(T.entry_by, { date: when.format(item.at), moderator: item.moderator })),
    item.length !== null && el("div", { class: "small" }, fill(T.entry_length, { length: item.length })),
    el("div", { class: "small" }, fill(T.entry_reason, { reason: item.reason })));
}

function historySection(player) {
  const history = player.history;
  $("history").hidden = !history;
  if (!history) return;
  const turn = (page) => { state.history = page; showPlayer(); };
  $("history").replaceChildren(el("h2", { class: "group-title" }, T.history), history.entries.length
    ? el("ul", { class: "group" }, ...history.entries.map((item) => entry(player, item)))
    : el("p", { class: "card muted" }, T.history_empty),
  el("div", { class: "pager" }, ...pager(history.page, history.pages, turn),
    el("span", { class: "muted total" }, fill(T.entries, { count: history.total }))));
}

async function showPlayer() {
  const asked = ++state.asked;
  const query = new URLSearchParams({ uuid: state.uuid, page: state.history });
  const answer = await load("api/player?" + query);
  if (asked !== state.asked) return;
  if (blocked(answer)) return;
  if (answer.error) {
    toast(answer.error, true);
    location.hash = "list=" + state.list;
    return;
  }
  const player = answer.data;
  notice("");
  $("settings").hidden = !player.settings;
  $("list-view").hidden = true;
  $("player-view").hidden = false;
  $("person").replaceChildren(avatar(player.name), el("span", { class: "who" },
    el("h1", {}, player.name), presence(player.online)), el("span", { class: "badges" }, ...badges(player)));
  punishSection(player);
  historySection(player);
}

// ---- Routing ----

function route() {
  const hash = new URLSearchParams(location.hash.slice(1));
  if ($("dialog").open) closeDialog();
  if (hash.has("player")) {
    if (state.uuid !== hash.get("player")) state.history = 1;
    state.uuid = hash.get("player");
    showPlayer();
  } else {
    const list = hash.get("list") || "online";
    if (list !== state.list) Object.assign(state, { list, page: 1, q: "" });
    $("q").value = state.q;
    showList();
  }
}

function refresh() {
  if (document.hidden || $("dialog").open) return;
  if (location.hash.startsWith("#player=")) showPlayer();
  else showList();
}

$("q").placeholder = T.search;
$("q").setAttribute("aria-label", T.search);
$("find").textContent = T.find;
$("settings").textContent = T.settings;
$("back").textContent = T.back;
$("loading").textContent = T.loading;
$("back").addEventListener("click", (event) => { event.preventDefault(); location.hash = "list=" + state.list; });
$("search").addEventListener("submit", (event) => { event.preventDefault(); find(); });
let typing;
$("q").addEventListener("input", () => {
  clearTimeout(typing);
  typing = setTimeout(() => { state.q = $("q").value.trim(); state.page = 1; showList(); }, 250);
});
window.addEventListener("hashchange", route);
document.addEventListener("visibilitychange", refresh);
setInterval(refresh, 15000);
route();
