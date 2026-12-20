// The channel points menu of the chat: the viewer's balance, the streamer's rewards and, on the
// second tab, the bot's commands (В-480): a press writes the command into the
// chat as if the viewer had typed it, so other platforms see an ordinary command. Above the
// rewards: the viewer's watch streak with the next reward and milestone
// (В-502), and instant playback of a YouTube video or sound for points (В-503). It opens above
// the message box like the emoji menu, and its code loads only on the first press. The rewards and
// commands a signed-in person uses most come first (В-638), then the rest in the streamer's order.
import { api, el, icon } from './common.js';
import { count, t } from './i18n.js';
import { clock, readClock } from './request-dialog.js';
import { frequent, refreshFrequent, splitFrequent } from './frequent.js';

let open = null;

/** Black or white, whichever reads better on the reward colour (WCAG relative luminance). */
function inkFor(color) {
  const match = /^#([0-9a-f]{6})$/i.exec(color || '');
  if (!match) return '#000';
  const channel = (offset) => {
    const value = parseInt(match[1].slice(offset, offset + 2), 16) / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4);
  // Contrast with black is (L + 0.05) / 0.05, with white 1.05 / (L + 0.05); they are equal at L ≈ 0.179.
  return luminance > 0.179 ? '#000' : '#fff';
}

/** Opens the rewards menu, or closes it when it is open. */
export function toggleRewards(chat) {
  if (open) { open.close(); return; }
  open = buildMenu(chat);
}

/** Reloads an open menu after the streamer changed the rewards. */
export function refreshRewards() {
  open?.reload();
}

const fill = (template, values) => template.replace(/\{(\w+)\}/g, (_, name) => values[name] ?? '');
/** The id of the instant playback card among the expanded rewards. */
const INSTANT = ':instant';
const UKRAINIAN_PLURAL = new Intl.PluralRules('uk');

function buildMenu(chat) {
  const composer = chat.form.closest('.composer');
  const balance = el('strong', { class: 'rewards-balance' });
  const list = el('div', { class: 'rewards-list', role: 'list' });
  const status = el('p', { class: 'rewards-status', role: 'status' });
  const earning = el('p', { class: 'rewards-earning note' });
  const tabs = el('div', { class: 'rewards-tabs', role: 'tablist', hidden: true });
  const menu = el('div', { class: 'rewards-menu', role: 'dialog', 'aria-label': t('rewards') },
    el('div', { class: 'rewards-head' },
      el('span', { class: 'rewards-title' }, icon('star-four-points-outline'), el('span', { text: t('rewards') })), balance,
      el('button', { type: 'button', class: 'icon-button', title: t('closeMenu'), 'aria-label': t('closeMenu'), onclick: () => close() }, icon('close'))),
    tabs, earning, list, status);
  let data = null;
  let tab = 'rewards';
  // Read once while the menu is open, so redeeming never moves the cards under the finger.
  const usage = frequent(chat);
  let often = null;

  /** The most used items under «Часто вживані», then the rest under «Інші»; without use, all as they are. */
  function grouped(items, keys, keyOf, draw) {
    const { top, rest } = splitFrequent(items, keys, keyOf);
    if (!top.length) return items.map(draw);
    const heading = (text) => el('h4', { class: 'menu-group', text });
    return [heading(t('frequent')), ...top.map(draw), ...(rest.length ? [heading(t('menuOthers')), ...rest.map(draw)] : [])];
  }

  function say(text, good = false) {
    status.textContent = text || '';
    status.classList.toggle('good', good);
  }

  async function reload() {
    try {
      const [loaded, lists] = await Promise.all([api('/api/v1/rewards'), usage]);
      data = loaded;
      often = lists;
    } catch (error) {
      say(error.message);
      return;
    }
    balance.textContent = data.points.text || '';
    // A reminder of what watching brings, so a price means something.
    const boost = data.boost?.mine ? ` ${fill(t('pointsBoostMine'), { multiplier: data.boost.mine, amount: data.boost.mine_per_hour_text })}`
      : data.boost?.best ? ` ${fill(t('pointsBoostBest'), { multiplier: data.boost.best })}` : '';
    earning.textContent = data.points.per_hour ? `${fill(t('pointsPerHour'), { amount: data.points.per_hour_text, chatting: data.points.per_hour_chatting_text })}${boost}` : '';
    chat.showPoints(data.points);
    const hasRewards = data.points.enabled && (data.rewards.length || data.instant || data.streak?.enabled);
    if (!hasRewards && data.commands?.length) tab = 'commands';
    drawTabs();
    draw();
  }

  /** «Нагороди» and «Команди бота» at the top, when there are commands to show. */
  function drawTabs() {
    tabs.hidden = !data.commands?.length;
    const button = (id, label) => el('button', { type: 'button', role: 'tab', class: 'rewards-tab', 'aria-selected': String(tab === id), text: label,
      onclick: () => { tab = id; drawTabs(); draw(); } });
    tabs.replaceChildren(button('rewards', t('rewards')), button('commands', t('botCommands')));
    earning.hidden = tab !== 'rewards';
  }

  /** The bot's commands; a press sends the command, or puts it into the box when it needs text after it. */
  function drawCommands() {
    list.replaceChildren(el('p', { class: 'rewards-earning note', text: t('commandsHint') }),
      ...grouped(data.commands, often?.command, (command) => command.name, (command) => {
        const press = () => {
          if (!chat.viewer) { say(t('signInToCommand')); return; }
          if (command.takes_text) {
            chat.input.value = `!${command.name} `;
            close();
            chat.input.focus();
            return;
          }
          if (chat.sendText(`!${command.name}`)) close();
        };
        return el('button', { type: 'button', class: 'command-card', role: 'listitem', onclick: press },
          el('span', { class: 'command-name' }, el('b', { text: `!${command.name}` }),
            command.moderators ? el('span', { class: 'pill', text: t('forModerators') }) : null,
            command.takes_text ? el('span', { class: 'note', text: t('commandTakesText') }) : null),
          command.preview ? el('span', { class: 'command-menu-preview', text: command.preview }) : null,
          command.aliases.length ? el('span', { class: 'note', text: `${t('commandAliases')}: ${command.aliases.map((alias) => `!${alias}`).join(', ')}` }) : null);
      }));
  }

  function draw(expanded = null) {
    if (tab === 'commands') { drawCommands(); return; }
    const extras = [streakBlock(), data.instant ? instantCard(expanded === INSTANT) : null].filter(Boolean);
    const cards = data.rewards.length ? grouped(data.rewards, often?.reward, (reward) => reward.id, (reward) => card(reward, reward.id === expanded))
      : [el('p', { class: 'rewards-empty', text: t('noRewards') })];
    list.replaceChildren(...extras, ...cards);
  }

  /** How many streams in a row, what the next one brings and how far the milestone is (В-502). */
  function streakBlock() {
    const streak = data.streak;
    if (!data.points.enabled || !streak?.enabled) return null;
    const box = el('section', { class: 'streak-block', 'aria-label': t('streakTitle') });
    const head = el('div', { class: 'streak-head' }, icon('fire'), el('strong', { text: t('streakTitle') }));
    box.append(head);
    if (!chat.viewer) {
      box.append(el('p', { class: 'note', text: t('streakSignIn') }));
      return box;
    }
    const { outlook } = streak;
    const streams = (number) => count(number, 'streams');
    head.append(el('span', { class: 'streak-count', text: outlook.count ? fill(t('streakLine'), { streams: streams(outlook.count) }) : t('streakNone') }));
    if (streak.best > outlook.count) head.append(el('span', { class: 'note', text: fill(t('streakBest'), { streams: streams(streak.best) }) }));
    const lines = [];
    if (streak.standing === 'credited') lines.push(t('streakCounted'));
    else if (streak.live) lines.push(fill(t('streakWatchNow'), { need: streak.watch_minutes, watched: Math.min(streak.watched_minutes, streak.watch_minutes) }));
    else lines.push(fill(t(outlook.count ? 'streakKeepNext' : 'streakStartNext'), { need: streak.watch_minutes }));
    lines.push(outlook.next_reward.base + outlook.next_reward.milestone > 0 ? fill(t('streakNext'), { points: streak.next_text }) : fill(t('streakStart'), { points: streak.next_paid_text }));
    if (outlook.next_milestone) {
      lines.push(fill(t('streakMilestone'), { streams: streams(outlook.next_milestone), points: streak.milestone_text, left: streams(outlook.next_milestone - outlook.count) }));
      box.append(milestoneDots(streak.milestone_every, outlook.count - (outlook.next_milestone - streak.milestone_every)));
    }
    box.append(...lines.map((text) => el('p', { class: 'streak-line', text })));
    return box;
  }

  /** «120 сирничків» with the streamer's names for the points, which are Ukrainian words. */
  function pointsText(number) {
    const [one, few, many] = data.points.names || [];
    if (!one) return String(number);
    const form = UKRAINIAN_PLURAL.select(number);
    return `${number} ${form === 'one' ? one : form === 'few' ? few : many}`;
  }

  /** One dot per stream up to the next milestone, the watched ones filled, as on Twitch's indicator. */
  function milestoneDots(every, done) {
    const dots = el('div', { class: 'streak-dots', role: 'img', 'aria-label': `${t('streakProgress')}: ${done} / ${every}` });
    if (every > 20) return dots;
    for (let index = 0; index < every; index += 1) dots.append(el('span', { class: index < done ? 'streak-dot done' : 'streak-dot' }));
    return dots;
  }

  /** Instant playback: a YouTube fragment plays at once, paid with points (В-503). */
  function instantCard(expanded) {
    const info = data.instant;
    const node = el('div', { class: 'reward-card instant-card', role: 'listitem' });
    const head = el('button', { type: 'button', class: 'reward-head', 'aria-expanded': String(expanded),
      onclick: () => draw(expanded ? null : INSTANT) },
    el('span', { class: 'reward-swatch' }, icon('play')),
    el('span', { class: 'reward-name', text: t('instantTitle') }),
    el('span', { class: 'reward-cost', text: fill(t('instantPerMinute'), { price: info.price }) }));
    node.append(head);
    if (!expanded) return node;
    const body = el('div', { class: 'reward-body' },
      el('p', { class: 'reward-prompt', text: fill(t('instantPrompt'), { price: info.price_text, max: clock(info.max_s) }) }));
    if (info.only_live && !info.live) body.append(el('p', { class: 'reward-note', text: t('instantNotLive') }));
    const link = el('input', { type: 'url', inputMode: 'url', placeholder: 'https://www.youtube.com/watch?v=…', autocomplete: 'off', spellcheck: false, 'aria-label': t('requestLink') });
    const from = el('input', { value: '0:00', inputMode: 'numeric', size: 7, 'aria-label': t('requestFrom') });
    const to = el('input', { value: clock(Math.min(info.max_s, 30)), inputMode: 'numeric', size: 7, 'aria-label': t('requestTo') });
    const found = el('p', { class: 'request-found' });
    const price = el('p', { class: 'note' });
    const play = el('button', { type: 'button', class: 'primary', disabled: !chat.viewer, text: chat.viewer ? t('instantTitle') : t('signInToRedeem') });
    const cost = () => {
      const start = readClock(from.value);
      const end = readClock(to.value);
      if (start === null || end === null || end <= start) return null;
      return Math.ceil(info.price * (end - start) / 60);
    };
    const showCost = () => {
      const points = cost();
      price.textContent = points === null ? '' : fill(t('instantCost'), { points: pointsText(points) });
      if (chat.viewer) play.textContent = points === null ? t('instantTitle') : fill(t('instantPlay'), { points: String(points) });
    };
    from.addEventListener('input', showCost);
    to.addEventListener('input', showCost);
    const check = el('button', { type: 'button', text: t('requestCheck'), onclick: async () => {
      say('');
      try {
        const video = await api('/api/v1/requests/preview', { method: 'POST', body: { url: link.value } });
        found.textContent = [video.title, video.author].filter(Boolean).join(' · ');
        if (video.start_hint) {
          from.value = clock(video.start_hint);
          to.value = clock(video.start_hint + Math.min(info.max_s, 30));
          showCost();
        }
      } catch (error) { found.textContent = ''; say(error.message); }
    } });
    play.addEventListener('click', async () => {
      const start = readClock(from.value);
      const end = readClock(to.value);
      if (start === null || end === null) { say(t('requestBadTime')); return; }
      play.disabled = true;
      try {
        const result = await api('/api/v1/me/requests/instant', { method: 'POST', body: { url: link.value, start_s: start, end_s: end } });
        data.points = { ...data.points, ...result.points };
        balance.textContent = data.points.text || '';
        chat.showPoints(data.points);
        draw();
        say(fill(t('instantDone'), { title: result.item.title || result.item.video_id }), true);
      } catch (error) {
        say(error.message);
        play.disabled = false;
      }
    });
    body.append(
      el('label', { class: 'field' }, t('requestLink'), el('div', { class: 'row' }, el('div', { class: 'grow' }, link), check)),
      found,
      el('div', { class: 'row request-fragment' }, el('label', { class: 'field' }, t('requestFrom'), from), el('label', { class: 'field' }, t('requestTo'), to)),
      price, play);
    node.append(body);
    showCost();
    if (matchMedia('(pointer: fine)').matches) queueMicrotask(() => link.focus());
    return node;
  }

  function card(reward, expanded) {
    const affordable = (data.points.balance ?? 0) >= reward.cost;
    const node = el('div', { class: 'reward-card', role: 'listitem' });
    node.style.setProperty('--reward-color', reward.color);
    node.style.setProperty('--reward-ink', inkFor(reward.color));
    const head = el('button', { type: 'button', class: 'reward-head', 'aria-expanded': String(expanded),
      onclick: () => draw(expanded ? null : reward.id) },
    el('span', { class: 'reward-swatch' }, icon('gift-outline')),
    el('span', { class: 'reward-name', text: reward.title }),
    el('span', { class: affordable ? 'reward-cost' : 'reward-cost short', text: String(reward.cost) }));
    node.append(head);
    if (!expanded) return node;
    const body = el('div', { class: 'reward-body' });
    if (reward.prompt) body.append(el('p', { class: 'reward-prompt', text: reward.prompt }));
    let input = null;
    if (reward.input_required) {
      input = el('textarea', { rows: 2, maxLength: 200, placeholder: t('rewardInput'), 'aria-label': t('rewardInput') });
      body.append(input);
    }
    if (reward.paused) body.append(el('p', { class: 'reward-note', text: t('rewardPaused') }));
    const redeem = el('button', { type: 'button', class: 'primary', disabled: reward.paused || !chat.viewer,
      text: chat.viewer ? `${t('redeemFor')} ${reward.cost}` : t('signInToRedeem') });
    redeem.addEventListener('click', async () => {
      redeem.disabled = true;
      try {
        const result = await api(`/api/v1/rewards/${encodeURIComponent(reward.id)}/redeem`, { method: 'POST', body: { input: input?.value || '' } });
        data.points = result.points;
        balance.textContent = data.points.text || '';
        chat.showPoints(data.points);
        draw();
        say(`${t('redeemed')} «${reward.title}»`, true);
      } catch (error) {
        say(error.message);
        redeem.disabled = false;
      }
    });
    body.append(redeem);
    node.append(body);
    if (input && matchMedia('(pointer: fine)').matches) queueMicrotask(() => input.focus());
    return node;
  }

  const onKey = (event) => { if (event.key === 'Escape') { event.stopPropagation(); close(); chat.input.focus(); } };
  const onOutside = (event) => { if (!menu.contains(event.target) && !chat.pointsButton.contains(event.target)) close(); };

  function close() {
    menu.remove();
    document.removeEventListener('keydown', onKey, true);
    document.removeEventListener('pointerdown', onOutside, true);
    chat.pointsButton.setAttribute('aria-expanded', 'false');
    open = null;
    refreshFrequent(chat);
  }

  document.addEventListener('keydown', onKey, true);
  document.addEventListener('pointerdown', onOutside, true);
  chat.pointsButton.setAttribute('aria-expanded', 'true');
  list.append(el('p', { class: 'rewards-empty', text: t('connecting') }));
  composer.append(menu);
  reload();
  return { close, reload };
}
