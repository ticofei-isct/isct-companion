//! Registering a semester on 教務Web. Core hands over the semester's chosen
//! courses once it finds the semester free of clashes, and the page adds
//! them one at a time: it presses the course's day button on the
//! registration timetable, searches the code in the picker that opens and
//! chooses the course's row. Each course gets one try. What it cannot place
//! stays in the queue, highlighted for the person to add by hand.
//!
//! It never presses エラーチェック, 本登録, 本登録解除 or a delete, nor
//! anything labelled like them: confirming the registration is the person's
//! (slotledger `constraint/school-write-boundary`, the exception for this
//! button). The person can stop it at any time, and the guide then only
//! points.

use app_rules::schedule::registration::{RegistrationCourse, SemesterRegistration};
use app_rules::workspace::dates::Term;
use serde::Serialize;
use thiserror::Error;

const MAX_ITEMS: usize = 40;

/// One course as the page shows and adds it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GuideItem {
    offering_id: String,
    code: String,
    title: String,
    /// 1 = Monday … 7 = Sunday; absent for an intensive course.
    day: Option<u8>,
    /// Human-readable slot, e.g. `3-4Q 月3-4`.
    slot: String,
}

impl GuideItem {
    fn of(course: &RegistrationCourse) -> Self {
        let quarters: Vec<String> = course
            .terms
            .iter()
            .filter_map(|term| Term::parse(term).ok())
            .map(|term| term.quarter.to_string())
            .collect();
        let quarters = format!("{}Q", quarters.join("-"));
        const DAYS: [&str; 8] = ["", "月", "火", "水", "木", "金", "土", "日"];
        let slot = match (course.day, course.periods) {
            (Some(day), Some([first, last])) if (1..=7).contains(&day) => {
                format!("{quarters} {}{first}-{last}", DAYS[usize::from(day)])
            }
            _ => format!("{quarters} 集中"),
        };
        Self {
            offering_id: course.offering_id.clone(),
            code: course.code.clone(),
            title: course.title.clone(),
            day: course.day,
            slot,
        }
    }
}

/// The queue a page runs, with the run its progress is kept under: a new
/// registration never picks up where an earlier one stopped.
#[derive(Clone, Debug, Default)]
pub(crate) struct Guide {
    items: Vec<GuideItem>,
    run: String,
}

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum GuideError {
    #[error("Too many courses for the registration guide.")]
    TooManyCourses,
    #[error("A registration guide item is invalid.")]
    InvalidItem,
    #[error("The semester has clashes to settle before registering.")]
    Clashes,
    #[error("The semester has no chosen course to register.")]
    NothingToAdd,
}

impl app_rules::error::Coded for GuideError {
    fn code(&self) -> app_rules::error::ErrorCode {
        use app_rules::error::ErrorCode as C;
        match self {
            Self::TooManyCourses => C::GuideTooManyCourses,
            Self::Clashes => C::RegistrationClashes,
            Self::InvalidItem | Self::NothingToAdd => C::InvalidInput,
        }
    }
}

fn bounded(value: &str, max: usize) -> bool {
    value.chars().count() <= max && !value.chars().any(char::is_control)
}

/// The queue that registers `registration` on 教務Web. A semester that
/// still clashes is refused, whatever the shell showed.
pub(crate) fn semester_guide(registration: &SemesterRegistration) -> Result<Guide, GuideError> {
    if !registration.clashes.is_empty() {
        return Err(GuideError::Clashes);
    }
    if registration.courses.is_empty() {
        return Err(GuideError::NothingToAdd);
    }
    let items = validate(registration.courses.iter().map(GuideItem::of).collect())?;
    Ok(Guide {
        items,
        run: uuid::Uuid::new_v4().simple().to_string(),
    })
}

/// Rejects anything that is not a plain, bounded course row.
fn validate(items: Vec<GuideItem>) -> Result<Vec<GuideItem>, GuideError> {
    if items.len() > MAX_ITEMS {
        return Err(GuideError::TooManyCourses);
    }
    for item in &items {
        let id_ok = item.offering_id.is_empty()
            || (item.offering_id.len() == 9
                && item.offering_id.bytes().all(|b| b.is_ascii_digit()));
        if !id_ok
            || item.code.is_empty()
            || !bounded(&item.code, 32)
            || !bounded(&item.title, 200)
            || !bounded(&item.slot, 60)
            || item.day.is_some_and(|day| !(1..=7).contains(&day))
        {
            return Err(GuideError::InvalidItem);
        }
    }
    Ok(items)
}

/// The script evaluated on 教務Web pages while a registration runs.
pub(crate) fn script(guide: &Guide) -> Option<String> {
    if guide.items.is_empty() {
        return None;
    }
    let queue = serde_json::to_string(&guide.items).ok()?;
    let run = serde_json::to_string(&guide.run).ok()?;
    Some(
        GUIDE_SCRIPT
            .replace("__QUEUE__", &queue)
            .replace("__RUN__", &run),
    )
}

const GUIDE_SCRIPT: &str = r#"(() => {
  if (location.hostname !== 'kyomu0.gakumu.titech.ac.jp') return;
  const queue = __QUEUE__;
  const run = __RUN__;
  const ID = 'isct-companion-guide';
  document.getElementById(ID)?.remove();
  document.getElementById(ID + '-style')?.remove();
  window.__isctCompanionGuide?.abort();
  const listening = new AbortController();
  window.__isctCompanionGuide = listening;
  const style = document.createElement('style');
  style.id = ID + '-style';
  style.textContent = `
    #${ID}{position:fixed;right:16px;bottom:16px;z-index:2147483647;width:300px;max-height:70vh;display:flex;flex-direction:column;
      font:13px/1.45 -apple-system,BlinkMacSystemFont,"Hiragino Sans",sans-serif;color:#1d2433;background:#fff;
      border:1px solid #d5dae3;border-radius:12px;box-shadow:0 12px 32px rgba(20,30,50,.22);overflow:hidden}
    #${ID} header{display:flex;align-items:center;gap:8px;padding:10px 12px;background:#2f4f7f;color:#fff}
    #${ID} header b{flex:1;font-size:13px}
    #${ID} button{font:inherit;border:1px solid #c9d0db;background:#fff;color:#1d2433;border-radius:7px;padding:3px 9px;cursor:pointer}
    #${ID} header button{border-color:transparent;background:rgba(255,255,255,.16);color:#fff}
    #${ID} .now{padding:12px;border-bottom:1px solid #eef0f4}
    #${ID} .now .code{font:600 12px ui-monospace,Menlo,monospace;color:#2f4f7f}
    #${ID} .now .title{font-size:15px;font-weight:650;margin:2px 0}
    #${ID} .now .slot{color:#5b6475}
    #${ID} .hint{margin-top:8px;padding:7px 9px;border-radius:8px;background:#f2f6fc;color:#2f4f7f}
    #${ID} .hint.warn{background:#fff4e5;color:#8a4b00}
    #${ID} .row{display:flex;gap:6px;margin-top:10px}
    #${ID} .row .grow{flex:1}
    #${ID} ol{margin:0;padding:6px 0;overflow:auto;list-style:none}
    #${ID} li{display:flex;gap:8px;padding:4px 12px;cursor:pointer;color:#5b6475}
    #${ID} li.current{background:#eef3fb;color:#1d2433;font-weight:600}
    #${ID} li.done{color:#2e7d4f}
    #${ID} li.hand{color:#8a4b00}
    #${ID} li i{font-style:normal;width:14px}
    #${ID}.min ol,#${ID}.min .now{display:none}
    .isct-companion-guide-target{outline:3px solid #2f7de1 !important;outline-offset:2px;border-radius:4px;animation:isct-companion-pulse 1.4s ease-in-out infinite}
    .isct-companion-guide-danger{outline:3px dashed #e07b00 !important;outline-offset:2px}
    .isct-companion-guide-match{background:#e7f6ec !important;outline:2px solid #2e9d5b !important}
    @keyframes isct-companion-pulse{50%{outline-color:rgba(47,125,225,.25)}}`;
  document.documentElement.appendChild(style);

  // The registration page and the picker window it opens share this run's
  // progress; a picker has its own sessionStorage, so it is localStorage.
  const key = 'isct-companion-guide:' + run;
  try {
    for (let i = localStorage.length - 1; i >= 0; i -= 1) {
      const other = localStorage.key(i);
      if (other?.startsWith('isct-companion-guide:') && other !== key) localStorage.removeItem(other);
    }
  } catch {}
  const load = () => {
    try { return { index: 0, steps: {}, ...JSON.parse(localStorage.getItem(key) || '{}') }; }
    catch { return { index: 0, steps: {} }; }
  };
  let state = load();
  const save = () => { try { localStorage.setItem(key, JSON.stringify(state)); } catch {} };
  const step = (position, name) => { state.steps[position] = name; state.active = position; state.at = Date.now(); save(); };

  // Every press goes through here, and nothing that confirms, checks,
  // releases, deletes or cancels is ever pressed.
  const DANGER = /本登録|登録確定|確定|エラーチェック|解除|削除|取消|取り消|キャンセル|ログアウト|regist|confirm|error ?check|delete|remove|cancel|log ?out|sign ?out|honto?u?roku|kaijo|sakujo|torikeshi/i;
  const label = (node) => [node.value, node.textContent, node.title, node.id, node.name, node.getAttribute('href')]
    .filter(Boolean).join(' ');
  // What a control says on screen, whole: a course title that happens to
  // contain "Add" is not an add button.
  const says = (node, words) => new RegExp(`^(${words})(する)?$`, 'i').test((node.value || node.textContent || '').trim());
  const press = (node) => {
    if (!node || DANGER.test(label(node))) return false;
    node.click();
    return true;
  };
  const shown = (node) => Boolean(node.offsetParent) && !node.disabled;
  const one = (nodes) => (nodes.length === 1 ? nodes[0] : null);
  const plain = (text) => (text || '').normalize('NFKC').replace(/\s+/g, '');

  const days = ['', '月', '火', '水', '木', '金', '土', '日'];
  const onTimetable = location.pathname.endsWith('/PID1_0.aspx');
  const listed = new Set();
  for (const block of document.querySelectorAll('table#timetable [data-jwc]')) listed.add(block.getAttribute('data-jwc'));
  for (const link of document.querySelectorAll('a[href*="jwc="]')) {
    const match = link.getAttribute('href').match(/jwc=(\d{9})/);
    if (match && (onTimetable || link.closest('table#timetable, table[id^="kamokuUnit_"]'))) listed.add(match[1]);
  }
  const statusText = (document.querySelector('#ctl00_ContentPlaceHolder1_ctl00_lblStatus2')?.textContent || '').trim();
  const locked = /本登録済|本登録$/.test(statusText);
  const added = (item) => onTimetable && Boolean(item.offeringId) && listed.has(item.offeringId);
  // pending, done, chosen (no offering to check it by), hand (the person
  // adds it) or failed (chosen, and 教務Web did not take it).
  const status = (position) => {
    const item = queue[position];
    if (added(item)) return 'done';
    const at = state.steps[position];
    if (at === 'chosen') return onTimetable && item.offeringId ? 'failed' : 'chosen';
    return at ? 'hand' : 'pending';
  };
  const addButton = (item) => item.day ? one([...document.querySelectorAll(`a[href*="btnAdd__${item.day}'"]`)]) : null;

  // On the registration timetable: the next course's day button. An earlier
  // try that came back without the course is the person's to finish.
  const advanceTimetable = () => {
    if (state.stopped || locked) return null;
    if (!document.querySelector('a[href*="btnAdd__"]')) return null;
    const busy = state.active;
    if (busy !== undefined && ['opened', 'searched'].includes(state.steps[busy]) && Date.now() - state.at < 120000 && !added(queue[busy])) {
      return busy;
    }
    const next = queue.findIndex((item, position) => status(position) === 'pending');
    if (next < 0) return null;
    state.index = next;
    const button = addButton(queue[next]);
    if (!button) { step(next, 'hand'); return advanceTimetable(); }
    step(next, 'opened');
    if (!press(button)) { step(next, 'hand'); return advanceTimetable(); }
    // A picker that never opens leaves the button to the person; once they
    // press it, the picker carries on.
    setTimeout(() => { state = load(); if (state.steps[next] === 'opened') { state.waiting = next; save(); render(); } }, 8000);
    return next;
  };

  // In the picker: the code in its search field, then the course's row.
  // `final` is false while a search that answers in place may still be
  // filling the page.
  const advancePicker = (final = true) => {
    const position = state.active;
    const item = queue[position];
    if (state.stopped || !item || !['opened', 'searched'].includes(state.steps[position]) || Date.now() - state.at > 120000) return;
    let fromRegistration = false;
    try { fromRegistration = Boolean(window.opener?.location.pathname.endsWith('/PID1_0.aspx')); } catch {}
    let inRegistration = false;
    try { inRegistration = decodeURIComponent(location.pathname).includes('/科目申告/'); } catch {}
    if (!fromRegistration && !inRegistration) return;
    const code = plain(item.code);
    const rows = [...document.querySelectorAll('tr')].filter((row) =>
      [...row.querySelectorAll('td, th')].some((cell) => plain(cell.textContent) === code)
      && ![...row.querySelectorAll('tr')].some((inner) => inner !== row && plain(inner.textContent).includes(code)));
    const ours = rows.filter((row) => {
      const ids = [...row.querySelectorAll('a[href*="jwc="]')].map((link) => (link.getAttribute('href').match(/jwc=(\d{9})/) || [])[1]);
      return !item.offeringId || !ids.length || ids.includes(item.offeringId);
    });
    const CHOOSE = '選択|追加|決定|select|add|choose';
    const row = one(ours);
    if (row) {
      const own = one([...row.querySelectorAll('input[type=submit], input[type=button], button, a[href]')]
        .filter((node) => shown(node) && says(node, CHOOSE)));
      const tick = one([...row.querySelectorAll('input[type=checkbox], input[type=radio]')].filter(shown));
      const apply = one([...document.querySelectorAll('input[type=submit], input[type=button], button')]
        .filter((node) => shown(node) && !row.contains(node) && says(node, CHOOSE)));
      if (own) { step(position, 'chosen'); if (!press(own)) step(position, 'hand'); return; }
      if (tick && apply) {
        tick.checked = true;
        tick.dispatchEvent(new Event('change', { bubbles: true }));
        step(position, 'chosen');
        if (!press(apply)) step(position, 'hand');
        return;
      }
      step(position, 'hand');
      return;
    }
    if (ours.length) { step(position, 'hand'); return; }
    if (state.steps[position] === 'searched') { if (final) step(position, 'hand'); return; }
    const fields = [...document.querySelectorAll('input[type=text], input[type=search], input:not([type])')].filter(shown);
    const field = one(fields) || one(fields.filter((node) => /code|コード|kamokucd|kamoku_?cd/i.test(label(node) + ' ' + (node.closest('tr')?.textContent || ''))));
    const search = one([...document.querySelectorAll('input[type=submit], input[type=button], button')]
      .filter((node) => shown(node) && says(node, '検索|search')));
    if (!field || !search) { step(position, 'hand'); return; }
    field.value = item.code;
    field.dispatchEvent(new Event('input', { bubbles: true }));
    field.dispatchEvent(new Event('change', { bubbles: true }));
    step(position, 'searched');
    if (!press(search)) { step(position, 'hand'); return; }
    // A search that posts the page back runs this script again; one that
    // answers in place is looked at a few times before giving up.
    for (const [wait, last] of [[1500, false], [4000, false], [8000, true]]) {
      setTimeout(() => { state = load(); advancePicker(last); render(); }, wait);
    }
  };

  const panel = document.createElement('section');
  panel.id = ID;
  const h = (tag, props = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };
  const clearMarks = () => {
    for (const cls of ['isct-companion-guide-target', 'isct-companion-guide-danger', 'isct-companion-guide-match'])
      for (const node of document.querySelectorAll('.' + cls)) node.classList.remove(cls);
  };

  // Where the person adds a course by hand: what the guide always pointed at.
  const point = (item, hints) => {
    if (onTimetable) {
      const add = addButton(item);
      if (add) {
        add.classList.add('isct-companion-guide-target');
        add.scrollIntoView({ block: 'center', behavior: 'smooth' });
        hints.push(['', `Click ${days[item.day]} in the header, then search ${item.code}.`]);
      } else {
        const byCourse = document.querySelector('a[href$="PID1_1.aspx"]');
        byCourse?.classList.add('isct-companion-guide-target');
        hints.push(['', `Open 科目から and search ${item.code}.`]);
      }
      return;
    }
    const cells = [...document.querySelectorAll('td, span, a')].filter(
      (node) => node.children.length === 0 && (node.textContent || '').includes(item.code));
    const rows = new Set(cells.map((node) => node.closest('tr') || node));
    for (const row of rows) row.classList.add('isct-companion-guide-match');
    const first = [...rows][0];
    if (first) {
      first.scrollIntoView({ block: 'center', behavior: 'smooth' });
      hints.push(['', `Found ${item.code}. Add it with the row's own button.`]);
    } else {
      const field = [...document.querySelectorAll('input[type=text], input:not([type])')].find((node) => node.offsetParent);
      field?.classList.add('isct-companion-guide-target');
      hints.push(['', `Search for ${item.code}${field ? ' in the highlighted field' : ''}.`]);
    }
  };

  const render = () => {
    clearMarks();
    let index = Math.min(state.index || 0, queue.length - 1);
    const item = queue[index];
    const counts = queue.map((_, position) => status(position));
    const left = counts.filter((value) => value === 'pending').length;
    const hand = counts.filter((value) => value === 'hand' || value === 'failed').length;
    const hints = [];
    const running = !state.stopped && !locked && left > 0;
    if (locked && onTimetable) {
      hints.push(['warn', 'Registration is final (本登録済). The app does not release it: adding needs 本登録解除 first, then 本登録 again before the deadline.']);
      const release = [...document.querySelectorAll('input[type=submit], button')].find((node) => /本登録解除/.test(node.value || node.textContent || ''));
      release?.classList.add('isct-companion-guide-danger');
    }
    const now = status(index);
    if (state.waiting === index && state.steps[index] === 'opened') {
      hints.push(['warn', `Nothing opened. Press the highlighted ${days[item.day] || ''} yourself; the app searches and chooses ${item.code} in the window that opens. If a window is open already, search ${item.code} there.`]);
      addButton(item)?.classList.add('isct-companion-guide-target');
    } else if (now === 'done') {
      hints.push(['', 'On 教務Web ✓']);
    } else if (now === 'chosen') {
      hints.push(['', `Chosen. Check that ${item.code} is on the timetable.`]);
    } else if (now === 'failed') {
      hints.push(['warn', `教務Web did not take ${item.code}. Read its message, then add it by hand if it should be there.`]);
      point(item, hints);
    } else if (now === 'hand') {
      hints.push(['warn', 'The app could not place this one. Add it by hand:']);
      point(item, hints);
    } else if (running) {
      hints.push(['', `Adding ${item.code}…`]);
    } else {
      point(item, hints);
    }
    if (onTimetable && left === 0) {
      hints.push(['', hand
        ? `${hand} to add by hand (marked !). Then check the timetable, run the error check and 本登録 yourself.`
        : 'Every course is in. Check the timetable, run the error check, then 本登録 yourself.']);
    }
    const go = (position) => { state.index = position; save(); render(); };
    const nowBox = h('div', { className: 'now' },
      h('div', { className: 'code', textContent: item.code }),
      h('div', { className: 'title', textContent: item.title }),
      h('div', { className: 'slot', textContent: item.slot }),
      ...hints.map(([kind, text]) => h('div', { className: 'hint' + (kind ? ' ' + kind : ''), textContent: text })),
      h('div', { className: 'row' },
        h('button', { type: 'button', textContent: '‹', title: 'Previous', disabled: index === 0, onclick: () => go(index - 1) }),
        h('button', { type: 'button', className: 'grow', textContent: 'Copy code', onclick: (event) => {
          navigator.clipboard?.writeText(item.code).then(() => { event.target.textContent = 'Copied ✓'; }, () => {});
        } }),
        h('button', { type: 'button', textContent: '›', title: 'Next', disabled: index >= queue.length - 1, onclick: () => go(index + 1) })));
    const mark = { done: '✓', chosen: '✓', hand: '!', failed: '!' };
    const list = h('ol', {}, ...queue.map((entry, position) => h('li', {
      className: (position === index ? 'current ' : '') + ({ done: 'done', chosen: 'done', hand: 'hand', failed: 'hand' }[counts[position]] || ''),
      onclick: () => go(position),
    }, h('i', { textContent: mark[counts[position]] || String(position + 1) }), h('span', { textContent: `${entry.code} ${entry.title}` }))));
    const minimized = panel.classList.contains('min');
    panel.replaceChildren(
      h('header', {},
        h('b', { textContent: `Registering · ${queue.length - left - hand}/${queue.length}` }),
        running ? h('button', { type: 'button', textContent: 'Stop', title: 'Stop adding; the guide only points from here', onclick: () => { state.stopped = true; save(); render(); } }) : '',
        h('button', { type: 'button', textContent: minimized ? '▴' : '▾', title: 'Minimize', onclick: () => { panel.classList.toggle('min'); render(); } })),
      nowBox, list);
  };

  addEventListener('storage', (event) => {
    if (event.key !== key) return;
    state = load();
    if (onTimetable && state.steps[state.active] === 'hand') advanceTimetable();
    render();
  }, { signal: listening.signal });
  if (onTimetable) advanceTimetable(); else advancePicker();
  render();
  document.body.appendChild(panel);
})()"#;

#[cfg(test)]
#[path = "../tests/school__browser__kyomu_guide.rs"]
mod tests;
