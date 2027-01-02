// SyrnykCast: the site's interface in English (en). This is the reference file.
//
// To translate the site, copy en.js to xx.js (xx is your language's code, such as pl or de),
// translate the texts and follow docs/TRANSLATING.md. English (en.js) is the reference: every
// language has exactly its keys and its {variables}, and scripts/locales.mjs checks that.
//
// A translation into the muscovite language (ru) will never be part of an official SyrnykCast
// release: muscovy is waging a war against Ukraine, SyrnykCast refuses a muscovite interface, and a
// pull request that adds one is closed (see «Region policy» in AGENTS.md).
//
// How to read this file
// - Each line is `key: 'text',`. Translate the text only: keep the key, the quotes and the comma.
//   Text with an apostrophe (') is written in double quotes ("…").
// - Words in braces, such as {name} or {count}, are filled in by the site. Keep each one exactly as
//   it is, in Latin letters, once; move it wherever your sentence needs it. The comment above the
//   line says what it holds.
// - «Button: at most N characters»: N is the longer of the current Ukrainian and English texts, and
//   both fit on a phone. Longer text may wrap onto a second line; check it at phone width.
// - Plural forms: a word after a number has three keys, xOne, xFew and xMany. The site picks one
//   by your language's plural rules (Intl.PluralRules): «one» → xOne, «few» → xFew, any other
//   category → xMany. Ukrainian: 1, 21, 31 → One; 2–4, 22–24 → Few;
//   0, 5–20, 25–30 → Many. English: 1 → One, everything else → Many (xFew is never shown, but keep
//   it). The number itself is not part of the text.
// - Sections follow the screens. A comment «Shown in: …» lists the places of a shared string.

export default {
  // ── Shared: strings shown in several places ──
  // Shown in: «Subscribe» window, viewer page.
  // Button: at most 11 characters.
  subscribe: 'Subscribe',
  // Shown in: «Appearance» window, «Subscribe» window.
  // Button: at most 11 characters.
  copied: 'Copied',
  // Shown in: account window, viewer page.
  // Button: at most 7 characters.
  signIn: 'Sign in',
  // Shown in: «Request a video» window, points menu.
  requestLink: 'YouTube video link',
  // Shown in: «Request a video» window, points menu.
  // Button: at most 10 characters.
  requestCheck: 'Check',
  // Shown in: «Request a video» window, points menu.
  requestFrom: 'From',
  // Shown in: «Request a video» window, points menu.
  requestTo: 'To',
  // Shown in: OBS alerts, «Cinema» window, «Request a video» window.
  // {name} is who ordered it.
  requestBy: 'requested by {name}',
  // Shown in: «Request a video» window, points menu.
  requestBadTime: 'Write the time like 1:30 or 1:02:03.',
  // Shown in: OBS alerts, «Cinema» window.
  cinemaNow: 'Watching now',
  // Shown in: OBS alerts, «Cinema» window.
  // {n} is the film's length in minutes.
  filmMinutes: '{n} min',
  // Shown in: player, viewer page.
  returning: 'The streamer lost the connection. The stream goes on by itself as soon as OBS connects again.',
  waiting: 'Offline right now. This page connects by itself when the stream starts.',
  // Shown in: chat, player, points menu.
  connecting: 'Connecting…',
  messageReturned: 'The connection broke and the message did not get through. It is back in the box: send it again.',
  messageLost: 'The connection broke and this did not get through: {text}',
  signInToWatch: 'Only signed-in people can watch this stream. Sign in to see it.',
  noWebrtc: 'This browser has no WebRTC, so the live stream cannot play here. Open the page in Firefox, Chrome or Safari. Stream recordings work here too.',
  noDecoder: 'The browser receives the video but has nothing to show it with (H.264), so only the sound plays. Firefox downloads the needed part by itself a few minutes after its first start: wait and reload the page, or open it in Chrome or Safari.',
  // Shown in: the player on other sites (/embed).
  embedOpenSite: 'Watch on the channel\'s site',
  // Shown in: player, viewer page.
  high: 'High',
  // Shown in: «Cinema» window, player, «Subscribe» window, viewer page.
  medium: 'Medium',
  // Shown in: player, viewer page.
  low: 'Low',
  // Shown in: account window, chat, «Appearance» window.
  // Button: at most 9 characters.
  cancel: 'Cancel',
  // Shown in: account window, viewer page.
  bluesky: 'Bluesky',
  // Shown in: account window, chat admission.
  // Button: at most 4 characters.
  next: 'Next',
  // Shown in: account window, chat requests, ban evasion queue, chat admission, chat, «Cinema» window, filter queue, game card, notification bell, «My packs» window, profile, «Request a video» window, «Subscribe» window, person's card.
  // Button: at most 7 characters.
  close: 'Close',
  // Shown in: chat, emoji menu.
  emotes: 'Emoji',
  // Shown in: account window, settings, name plate, name gradient, profile.
  // Button: at most 8 characters.
  save: 'Save',
  // Shown in: ban evasion queue, chat.
  banEvasionQueue: 'Looks like ban evasion',
  // Shown in: clip panel, player.
  clipTitle: 'Clip',
  // Shown in: chat, profile.
  profileTitle: 'Profile',
  // Shown in: profile, person's card.
  // Button: at most 12 characters.
  achievements: 'Achievements',
  // Shown in: name plate, name gradient, profile.
  colorSquare: 'Saturation and brightness',
  // Shown in: name plate, name gradient, profile.
  colorHue: 'Hue',
  // Shown in: name plate, name gradient, profile.
  colorCode: 'Colour code',
  // Shown in: name plate, name gradient, profile.
  saved: 'Saved.',
  // Shown in: chat, filter queue.
  filterQueue: 'Removed by the filter',
  // Shown in: chat admission, chat, viewer page.
  rulesTitle: 'Chat rules',
  // Shown in: emoji menu, points menu, sticker menu.
  closeMenu: 'Close',
  // Shown in: chat admission, chat.
  admissionRejected: 'The moderators declined your previous request. You can send it again.',
  // Shown in: chat admission, chat.
  admissionRefused: 'You have not been let into the chat of this channel.',
  // Shown in: chat admission, chat.
  admissionWelcome: 'You are in the chat. Go ahead and write!',
  // Shown in: chat requests, chat.
  admissionQueue: 'Chat requests',
  // Shown in: chat requests, ban evasion queue.
  admissionShowDecided: 'Show decided',
  // Shown in: chat, points menu.
  // Button: at most 16 characters.
  rewards: 'Point rewards',
  // Shown in: chat badges, filter queue, studio, person's card.
  platform_twitch: 'Twitch',
  // Shown in: chat badges, filter queue, studio, person's card.
  platform_youtube: 'YouTube',
  // Shown in: chat badges, filter queue, studio, person's card.
  platform_syrnykcast: 'This site',
  // Shown in: chat, person's card.
  // Button: at most 17 characters.
  userCard: 'About this person',
  // Shown in: filter queue, person's card.
  timeoutLength: 'Timeout length',
  banDeleteAll: 'With a ban, delete all of their messages, not only the last hour',
  // Shown in: filter queue, person's card.
  for_minute: '1 minute',
  // Shown in: filter queue, person's card.
  for_tenMinutes: '10 minutes',
  // Shown in: filter queue, person's card.
  for_hour: '1 hour',
  // Shown in: filter queue, person's card.
  for_day: '1 day',
  // Shown in: chat, person's card.
  moderatorDecision: 'Moderator decision',
  // Shown in: «Appearance» window, person's card.
  done: 'done',
  // Shown in: filter queue, person's card.
  // Button: at most 7 characters.
  tool_timeout: 'Timeout',
  // Shown in: filter queue, person's card.
  // Button: at most 8 characters.
  tool_ban: 'Ban',
  // Shown in: «My packs» window, sticker menu.
  packRemoveItem: 'Remove',
  // Shown in: «Subscribe» window, viewer page.
  freeSiteNow: 'The site is free now: no subscription is needed, everything is open to everyone.',
  // Shown in: chat, sticker menu.
  stickersAndMedia: 'Stickers and media',
  // Shown in: chat, points menu.
  streakTitle: 'Watch streak',
  // Shown in: the fundraising goal block (viewer page, emoji menu, sticker menu). Its heading when the streamer gave the goal no title.
  goalTitle: 'Fundraising goal',
  envelopeTitle: 'ПриватБанк envelope',
  envelopeButton: 'Top up the envelope',
  checkTitle: 'Access check',
  checkIntro: 'Open this page on a phone over mobile internet, with Wi-Fi off. That shows whether people outside can connect to you.',
  checkAgain: 'Check again',
  checkRunning: 'Checking…',
  checkWorks: 'works',
  checkFails: 'does not work',
  checkHttpsOk: 'The certificate is in place, the page is secure.',
  checkHttpsNo: 'The page is open without HTTPS.',
  checkChat: 'Chat',
  checkChatOk: 'The chat connection works.',
  checkChatNo: 'Check the Caddy settings.',
  checkVideo: 'Video port',
  checkVideoNoWebrtc: 'This browser has no WebRTC, so the video port cannot be checked here. Open the page in Firefox, Chrome or Safari.',
  checkVideoOk: 'The UDP port is reachable from outside.',
  checkVideoNo: 'Open the UDP port in the firewall and on the router, then run the setup wizard again.',
  helpTitle: 'Help',
  tomatoThrow: 'Throw a tomato',
  tomatoAim: 'Tap the video',
  tomatoPrice: 'One tomato: {price} from the wallet',
  tomatoFree: 'Tomatoes are free',
  tomatoFrom: 'A tomato from {name}',
  ttsViewer: 'Read the chat aloud',
  ttsViewerVolume: 'Chat reading volume',
  ttsViewerNoVoice: 'This device has no voice that works offline',
  latestVideo: 'Latest video',
  latestPost: 'Latest post',
  latestOpenPost: 'Open the post',
  latestSpotify: 'Spotify playlist',
  latestSpotifyStart: 'Turn on the Spotify player',
  latestSpotifyNote: 'The player loads from Spotify, and Spotify sees this visit.',
  entryTomato: 'Tomato',
  siteQr: 'QR code of this site',
  siteQrHint: 'Point a phone camera at it to open this site.',
  qrTitle: 'QR code',
  qrNoEnvelope: 'No ПриватБанк envelope has been added, so there is no code yet. Add it in the owner\'s panel, section «ПриватБанк».',
  qrNoDonatello: 'Donatello is not connected, so the donation page has no code yet. Connect it in the owner\'s panel, section «Donatello».',
  envelopeQr: 'QR code to top up the envelope from a phone',
  goalArchive: 'Earlier goals: {n}',
  goalArchiveReached: 'Reached.',
  // Shown in: the fundraising goal block. {raised} is the amount raised and {target} the goal, each with the currency name, such as «500 coins».
  goalProgress: '{raised} of {target} raised',
  // Shown in: the fundraising goal block.
  goalPromise: 'Once it is reached, the channel’s stickers and emoji become free for everyone.',
  // Shown in: the fundraising goal block.
  goalReached: 'Goal reached: the channel’s stickers and emoji are now free for everyone.',
  // Shown in: the channel goals card on the viewer page (В-571). Its heading.
  channelGoalsTitle: 'Channel goals',
  // Shown in: the channel goals card, when the streamer gave a goal no title.
  channelGoalFollowers: 'Follower goal',
  channelGoalSubscribers: 'Subscriber goal',
  // Shown in: the channel goals card. {current} counted so far, {target} the goal.
  channelGoalProgress: '{current} of {target}',
  // Shown in: the channel goals card. {left} still to go.
  channelGoalLeft: '{left} to go',
  channelGoalReached: 'Goal reached!',

  // ── Viewer page (the site's main page, /): the player, the bar under it, the channel tabs and the «About» tab ──
  // A small label over the player: at most 6 characters.
  live: 'LIVE',
  // A small label over the player: at most 10 characters.
  offline: 'OFFLINE',
  reconnecting: 'CONNECTION LOST',
  // A word after a number that the site writes itself; most places use viewersOne/Few/Many.
  viewers: 'viewers',
  subscribersTitle: 'Channel subscribers',
  // {tier} is the tier name the streamer chose; {months} is the number of months.
  subscriberLine: '{tier}, month {months}',
  // Plural forms of one word: donationsOne, donationsFew, donationsMany (see «Plural forms» at the top). The number stands before the word.
  donationsOne: 'donation',
  donationsFew: 'donations',
  donationsMany: 'donations',
  supportTitle: 'Channel supporters',
  supportTop: 'Most generous',
  supportRecent: 'Latest donations',
  // Button: at most 23 characters.
  supportButton: 'Support on Donatello',
  goalDonateTo: 'Give to «{name}» on Donatello',
  jarTitle: 'monobank jar',
  jarProgress: '{raised} ₴ of {goal} ₴ raised',
  jarRaised: '{raised} ₴ raised',
  jarButton: 'Top up the jar',
  // Shown in: «Top up the jar» window.
  jarIntro: 'Choose what happens on stream and copy the comment. Paste it when you top up the jar: the site knows your choice by the short code. You can also choose nothing and just write a few words.',
  // {sum}: smallest top-up in hryvnias, such as 20.
  jarLeast: 'from {sum} ₴',
  jarSound: 'Sound',
  // Button: at most 9 characters.
  jarListen: 'Listen',
  jarVote: 'A vote in the poll',
  // {time}: a time, such as 21:30.
  jarVoteUntil: 'Runs until {time}.',
  jarVideo: 'A YouTube video',
  jarVideoSignIn: 'Sign in to choose a video: the queue of requests counts them by person.',
  // {min}, {max}: lengths, such as 0:05 and 1:00.
  jarVideoHint: 'A piece lasts from {min} to {max}. The site checks it now and once more when the donation comes.',
  // Button: at most 16 characters.
  jarVideoPick: 'Choose the piece',
  // {title}: the video. {from}, {to}: moments, such as 0:30 and 1:00. {until}: a day and a time.
  jarVideoPicked: 'Chosen: {title}, {from}–{to}. The code works once, until {until}.',
  jarVideoSound: 'The video plays with its own sound, so the sound you chose will not play.',
  jarWords: 'Your words for the alert',
  // {n}: characters left, {max}: 160.
  jarLeft: 'Characters left: {n} of {max}',
  // {sum}: hryvnias.
  jarNeeded: 'For your choice to work, top up the jar with at least {sum} ₴.',
  // Button: at most 19 characters.
  jarCopy: 'Copy the comment',
  // Button: at most 14 characters.
  jarOpen: 'Open the jar',
  jarNoRefund: 'The site cannot return money from the jar. If the code has a typo, the sum is too small or the video no longer passes the check, the donation counts as an ordinary one.',
  // Plural forms of one word: viewersOne, viewersFew, viewersMany (see «Plural forms» at the top). The number stands before the word.
  viewersOne: 'viewer',
  viewersFew: 'viewers',
  viewersMany: 'viewers',
  requestButton: 'Request a video',
  cinemaButton: 'Film night',
  unmute: 'Unmute (M)',
  mute: 'Mute (M)',
  fullscreen: 'Full screen (F)',
  auto: 'Auto',
  audioOnly: 'Audio only',
  mbps: 'Mbit/s',
  kbps: 'kbit/s',
  // {codec} is the name of the video format, such as «AV1».
  jerky: 'The stream has B-frames, which browsers show in jerks when live. The streamer can turn them off in OBS: Output → B-frames: 0.',
  unplayable: "Your browser cannot play this stream's video ({codec}). The sound keeps playing. Open the site in another browser or ask the streamer to turn on server-made qualities.",
  gameNow: 'Now playing',
  gameWhy: 'Why?',
  chatTab: 'Chat',
  aboutTab: 'About',
  // {name} is the name of the site (channel).
  aboutChannelNamed: 'About {name}',
  aboutEmptyTitle: 'The About section is empty',
  aboutEmptyHint: 'Every viewer sees it under the stream. Add a short description, links to your pages, the time of the next stream and panels: about you, the schedule, how to support the channel. Only you see this hint.',
  // Button: at most 21 characters.
  aboutFill: 'Fill in About',
  loginFailed: 'Sign-in failed. Please try again.',
  loginTaken: 'This account is already linked to another person.',
  loginBanned: 'Sign-in refused: this e-mail address belongs to a banned account. If this is a mistake, write to the site owner.',
  loginOwner: 'The owner signs in with the password only.',
  nextStream: 'Next stream',
  // Link: adds the announced stream to the viewer's calendar.
  toCalendar: 'To calendar',
  recordingsLink: 'Stream recordings',
  chatTitle: 'Stream chat',
  collapseChat: 'Collapse chat',
  expandChat: 'Show chat',
  theatre: 'Theatre mode (Alt+T)',
  // Button: at most 10 characters.
  share: 'Share',
  linkCopied: 'Link copied',
  uptime: 'Stream uptime',
  // Button: at most 10 characters.
  lookButton: 'Appearance',
  supportUkraineTitle: "Support Ukraine's defence",
  supportUkraineText: "Ukraine is defending itself against muscovy's full-scale invasion. Every donation to vetted funds helps.",
  // Button: at most 7 characters.
  follow: 'Follow',
  following: 'Following',
  followers: 'Followers',
  followSignIn: 'Sign in to follow the channel',

  // ── Player messages on the viewer page ──
  buffer: 'buffer',

  // ── Player buttons: picture in picture and listening with the screen off ──
  pictureInPicture: 'Picture in picture',

  // ── Player: going back in a live stream ──
  rewindBack: 'Back 10 s (J)',
  rewindSeek: 'Stream timeline',
  // Button: at most 6 characters.
  fallbackNote: 'The direct connection to the stream did not work, so the video comes the backup way through the site, a few seconds later.',
  fallbackUnplayable: 'The live stream comes as {codec}, which this browser does not show live, so the video comes the backup way, a few seconds later.',
  fallbackJerky: 'The stream has B-frames, which browsers show in jerks when live, so the video comes the backup way, a few seconds later.',
  fallbackNoDecoder: 'The browser has nothing to show the direct stream with (H.264), so the video comes the backup way, a few seconds later. Firefox downloads the needed part by itself: reload the page in a few minutes.',
  fallbackQuality: 'Backup way: {h}p',
  fallbackQualityUnknown: 'Backup way',
  rewindLive: 'Live',
  rewindPlay: 'Play (K)',
  rewindPause: 'Pause (K)',
  // {h} is the picture height in pixels, such as «720».
  rewindQuality: 'Recording: {h}p',
  rewindQualityUnknown: 'Recording',
  rewindOff: 'Going back appears when the site owner turns on «Stream recordings» or «Last minutes in memory» (admin → «Stream» tab).',
  rewindWaiting: 'The recording of this stream has not started yet. Going back appears in a few seconds.',
  rewindStopped: 'The stream recording stopped, so going back is not possible now. The site owner sees why in the admin: «Stream» tab → «Stream recordings».',
  rewindUnsupported: 'This browser does not play the latest minutes of the recording. Go back further or update the browser.',
  upscaleOn: 'Sharper enlargement: on',
  upscaleOff: 'Sharper enlargement: off',
  upscaleNote: "The recording is enlarged to the size of the screen with sharpening on your device's graphics card (the AMD FSR 1 approach). It adds no real detail: the recording does not have it.",

  // ── Player: the clip panel (a clip of the moment the viewer went back to) ──
  // {n} is a number of seconds.
  clipSeconds: '{n} s',
  clipMinutes: '{n} min',
  clipLength: 'Length',
  clipQuality: 'Quality',
  clipQualityOnly: 'Quality (as recorded)',
  // {h} is the picture height in pixels.
  clipAsRecorded: 'As recorded ({h}p)',
  clipAsRecordedUnknown: 'As recorded',
  // {h} is the picture height in pixels.
  clipUpscale: 'Make it {h}p',
  clipUpscaleNote: 'A clip made taller looks sharper than a plain enlargement, but it gains no real detail: the recording does not have it. It takes longer, up to a minute.',
  // {from} is the start in the recording (m:ss); {to} is the end in the recording (m:ss).
  clipRange: 'From {from} to {to}',
  // Button: at most 13 characters.
  clipSave: 'Save clip',
  // Button: at most 7 characters.
  clipClose: 'Close',
  clipMaking: 'Making the clip…',
  // {mb} is the file size in megabytes, such as «12.5».
  clipReady: 'The clip is ready ({mb} MB).',
  clipDownloadAgain: 'Download again',
  clipDownload: 'Download',
  chatClipMaking: 'Making a clip of the last {n} s. Only you see it.',
  clipSignIn: 'Sign in to save a clip.',
  clipBusy: 'Your previous clip is still being made, or the server is making several clips. Try again in a minute.',
  clipGone: 'The recording of this stream is gone.',
  clipFailed: 'The clip could not be made.',
  clipShareTitle: 'Clip title',
  // The title the clip gets unless the viewer writes another.
  clipTitleDefault: 'Stream clip',
  // Button: at most 15 characters.
  clipShare: 'Show in chat',
  clipShared: 'The clip is in the site chat.',
  clipShareGone: 'This clip is in the chat already, or its time ran out: make the clip again.',
  clipShareFailed: 'The clip could not be shown in chat.',

  // ── Viewer page: the card of the game being played ──
  aboutGame: 'About the game',
  gameLoading: 'Loading game details…',
  gameLoadFailed: 'Could not load the game details.',
  gameAlertHostile: 'Do not buy this game',
  gameAlertNotRecommended: 'This game is not recommended',
  gameAlertTranslation: 'The translation was made from muscovite',
  gameAlertQuestion: 'Worth checking first',
  gameNoEndorsement: 'Seeing a game on stream does not mean it is worth buying.',
  gameWhere: 'Where to find it',
  gameDataFrom: 'Data',
  gameAddedByStreamer: 'Added by the streamer',
  gameMore: 'More details',
  gameUnchecked: 'The game catalog is unavailable right now, so this game has not been checked yet.',

  // ── Viewer page: the bell next to «Follow» (browser notifications when the stream starts) ──
  // Button: at most 9 characters.
  notifyOffer: 'Notify me',
  notifyOfferTitle: 'Notify me when the stream starts',
  notifyOn: 'Stream notifications are on. Press to turn them off',
  notifyBlocked: 'The browser blocks notifications for this site. Allow them (the icon next to the site address → «Notifications») and press the bell again.',
  notifyFailed: 'Could not turn on notifications. Browsers do not allow them in private windows; in a normal window, please try again later.',

  // ── Viewer page, «About» tab: viewer ratings ──
  ratingsTitle: 'Ratings',
  ratingsEmpty: 'Nobody in the ratings for this time yet.',
  ratingsNote: 'Only people signed in on the site. To stay out of the ratings: «My account».',
  ratingChatters: 'Wrote most in chat',
  ratingGifters: 'Gave most subscriptions',
  ratingSubscribers: 'Subscribed longest',
  ratingWatchers: 'Most hours watched',
  ratingStreaks: 'Longest watch streaks',
  ratingClippers: 'Kept most clips',
  // {n} is a number of months.
  ratingMonths: '{n} mo.',
  // {n} is a number of hours.
  ratingHours: '{n} h',
  ratingPeriod_week: 'Week',
  ratingPeriod_month: '30 days',
  ratingPeriod_all: 'All time',

  // ── Viewer page: the sign-in window and the account window ──
  // Button: at most 8 characters.
  signOut: 'Sign out',
  onlyThisBrowser: 'You are signed in only in this browser.',
  otherSignIns: 'Other browsers where you are signed in: {count}. The latest such sign-in: {time}.',
  endOtherSignIns: 'Sign out on all other devices',
  otherSignInsEnded: 'Done. You are now signed in only in this browser.',
  studio: 'Studio',
  settings: 'Settings',
  chooseLogin: 'Sign in',
  profileLogin: 'Sign in with a profile',
  fediverse: 'Fediverse',
  peertube: 'PeerTube',
  forgejo: 'Forgejo',
  gitea: 'Gitea',
  domain: 'Own domain',
  account: 'Your account',
  accountHint: 'For example olena@social.example.ua',
  blueskyHint: 'For example olena.bsky.social',
  forgejoHint: 'For example olena@codeberg.org',
  giteaHint: 'For example olena@gitea.com',
  anyServer: 'Any server works: type your name and the server address joined by @.',
  domainHint: 'For example olena.example.ua',
  // Button: at most 10 characters.
  check: 'Verify',
  // Button: at most 13 characters.
  ownerLogin: 'Owner sign-in',
  password: 'Password',
  authCode: 'App code or recovery code',
  proofHelp: 'Add this code to your profile description, save it and press Verify. You can remove it afterwards.',
  newName: 'New name',
  nameTaken: 'This name or a very similar one is taken.',
  nameTakenFree: 'Free:',
  nameTakenHint: 'A dash, an underscore or a look-alike letter does not make a name different; the digit 2, 8 or 9 does.',
  proofDomain: 'Create the file /.well-known/syrnykcast-proof with this code on your domain and press Verify.',
  myAccount: 'My account',
  linked: 'Linked accounts',
  // Button: at most 16 characters.
  useAvatar: 'Use this picture',
  // Button: at most 12 characters.
  noAvatar: 'No picture',
  // Button: at most 10 characters.
  unlink: 'Unlink',
  // Button: at most 18 characters.
  addAccount: 'Link another',
  chatLinkTitle: 'Twitch and YouTube chat',
  chatLinkHint: "Do you write in Twitch or YouTube chat from an account you don't sign in with here? Link it with a code, and your messages there will carry your profile: badges, name colour and settings.",
  chatLinkButton: 'Link a chat',
  chatLinkCode: 'Write this in Twitch or YouTube chat during a stream: {command}. The code works for {minutes} min and only once.',
  chatLinked: '{platform}, linked accounts: {count}',
  privacyLink: 'What this site knows about you, and why it keeps no IP address',
  hideFromRatings: 'Do not show me in the ratings',
  deleteAccount: 'Delete account',
  deleteAccountNote: 'Your profile, linked accounts, messages, clips, stickers, points, the money in your wallet and a paid subscription disappear for good. They cannot be brought back. You can download your data as a file first. The site’s backups keep the account until they are deleted.',
  deleteAccountName: 'To confirm, type your name: {name}',
  deleteAccountButton: 'Delete for good',
  deleteAccountConfirm: 'Delete the account for good?',
  myDataDownload: 'Download my data',
  myDataNote: 'A JSON file with everything the site keeps about you: profile, messages, wallet, subscriptions, stickers and clips. It has no passwords or sign-in sessions.',

  // ── Account window and a person's profile: achievements and the chat look ──
  earnedOn: 'earned',
  // Button: at most 9 characters.
  takeBack: 'Take back',
  // Button: at most 16 characters.
  giveAchievement: 'Give achievement',
  joined: 'On the site since',
  messagesCount: 'Messages',
  hoursOnStream: 'Hours on streams',
  noAchievements: 'No achievements yet.',
  chatLook: 'How I look in chat',
  // {n} is the largest number of achievements shown.
  chatLookHint: "Pick up to {n} achievements to show next to your name, and a name colour. If the colour is hard to read on someone's theme, the site adjusts it a little.",
  ownNameColor: 'My own name colour',
  earlierNames: 'Earlier',
  until: 'until',

  // ── Profile: the subscriber's name gradient ──
  nameStyleTitle: 'Gradient name',
  nameFontTitle: 'Name font',
  nameFontHint: 'For subscribers of the channel: your name in a font of its own, the same for everybody in chat, so people know you by it. Messages keep the site\'s font. Shown while the subscription lasts.',
  nameFontNone: 'The site\'s font',
  nameFontRemoved: 'The name is back in the site\'s font.',
  nameFont_caveat: 'Handwritten (Caveat)',
  nameFont_pacifico: 'Calligraphic (Pacifico)',
  nameFont_unbounded: 'Wide (Unbounded)',
  nameFont_jura: 'Technical (Jura)',
  'nameFont_montserrat-alternates': 'Geometric (Montserrat Alternates)',
  nameStyleHint: 'For subscribers of the channel: the name flows through 2 to 4 colours, and a texture of your own can lie over it. Shown in chat while the subscription lasts.',
  nameZones: 'How many colours',
  // {n} is the colour's number, 1 to 4.
  nameZone: 'Colour {n}',
  nameTexture: 'Texture (a PNG, GIF, WebP or JPEG picture)',
  nameTextureReady: 'Texture uploaded. Press «Save».',
  nameTextureFailed: 'The texture could not be uploaded.',
  // Button: at most 12 characters.
  nameTextureRemove: 'No texture',
  // Button: at most 19 characters.
  nameStyleRemove: 'Remove the gradient',
  nameStyleRemoved: 'Gradient removed.',
  nameStyleHintFree: 'The name flows through 2 to 4 colours, and a texture of your own can lie on top. It shows in the chat.',

  // ── Profile: the plate under the name ──
  namePlateTitle: 'Name plate',
  namePlateHint: 'A coloured background under your name in chat. The site keeps the name readable: a plate too close to its colour cannot be saved, and where the contrast is weak the letters get an outline.',
  platePresetsLight: 'Light colours',
  platePresetsDark: 'Dark colours',
  platePresetsMulti: 'Multicolour',
  plateCustom: 'My own',
  platePresetNote: 'A ready-made look changes the name colour too.',
  plateShape: 'Shape',
  plateSquare: 'Square',
  plateRound: 'Rounded',
  plateColours: 'Plate colours',
  // {n} is the colour's number.
  plateColour: 'Plate colour {n}',
  plateClear: 'The name reads well.',
  plateOutline: 'The name gets an outline so it can be read.',
  plateRefused: 'The name cannot be seen on this plate. Choose another colour.',
  plateForSubscribers: 'For subscribers',
  // Button: at most 16 characters.
  plateRemove: 'Remove the plate',
  plateRemoved: 'Plate removed.',
  platePreviewLight: 'On a light background',
  platePreviewDark: 'On a dark background',

  // ── The «Subscribe» window: subscription tiers, the wallet and gifts ──
  subscribeTitle: 'Channel subscription',
  // Button: at most 9 characters.
  copy: 'Copy',
  // Plural forms of one word: minutesOne, minutesFew, minutesMany (see «Plural forms» at the top). The number stands before the word.
  minutesOne: 'minute',
  minutesFew: 'minutes',
  minutesMany: 'minutes',
  perkStickers: 'stickers and GIFs in chat',
  // {minutes} is minutes with their word, such as «30 minutes» (made from minutesOne/Few/Many).
  perkRequests: 'YouTube video and music requests on stream: {minutes} a month',
  perkFilm: 'or one film of your choice instead of the minutes',
  // {multiplier} is a multiplier such as «×1.5».
  perkPoints: 'points for watching {multiplier}',
  perkBadge: 'a subscriber badge that grows with the months',
  tierMine: 'Your tier',
  // {tier} is the tier name; {date} is the last day of the subscription; {months} is months in total.
  subscribedLater: 'Then, already paid: the «{tier}» tier until {date}.',
  subscribedUntil: 'You have «{tier}» until {date}, months in all: {months}.',
  fluxerTitle: 'Fluxer community',
  fluxerNote: 'Subscribers have a community on Fluxer. The invite works once and for a day.',
  fluxerInvite: 'Get an invite',
  fluxerOpen: 'Open the invite',
  fluxerReady: 'Once you join, you get the subscriber role within a few minutes.',
  fluxerNotLinked: "To get the subscriber role, sign in to the site with Fluxer: otherwise the site does not know who you are on Fluxer.",
  fluxerJoined: "I'm in the community",
  fluxerJoinedDone: 'Checking. The role appears within a minute.',
  // {tier} is the tier name; {date} is the last day of the trial.
  trialUntil: 'You have a trial of «{tier}» through {date}: a gift from the streamer that ends by itself.',
  chooseTier: 'Subscription tier',
  payFor: 'How many months:',
  // {n} is the number of months.
  // Button: at most 8 characters.
  monthsChoice: '{n} mo.',
  monthlyLimits: 'Request minutes and the film come with each paid month separately: paying ahead extends the subscription but does not add the limits up.',
  subscribeNote: 'The code ties the donation to your account: the name in Donatello can be anything, and nobody can guess the code.',
  walletBalance: 'In the wallet',
  // Button: at most 7 characters.
  refreshWallet: 'Refresh',
  topUpTitle: 'How to top up the wallet',
  topUpStep1: 'Copy your code:',
  topUpStep2: 'Press «Open Donatello», paste the code into the donation message and send any amount.',
  topUpStep2Jar: 'Press «Top up the jar», paste the code into the comment and send any amount in hryvnias.',
  topUpJarToo: "Or top up the streamer's monobank jar with the same code in the comment.",
  // {rate} is what one hryvnia buys, with the currency name, such as «10 coins».
  topUpStep3: 'Each hryvnia brings {rate}. The wallet fills up by itself within seconds, even when nobody is live.',
  topUpTransfer: 'A bank transfer works too: {details}. Write the code {code} in the payment purpose. The streamer credits such a transfer by hand, so the wallet fills up later.',
  topUpStep2Transfer: 'Send a transfer to the details below and write the code in the payment purpose.',
  topUpTransferAuto: 'By transfer: {details}. Write the code {code} in the payment purpose: the wallet is topped up by itself within a few minutes.',
  walletHistory: 'Wallet history',
  entryDonation: 'Donation',
  entrySubscription: 'Subscription',
  entryOwner: 'From the streamer',
  // {to} is the recipient's name.
  entryGift: 'Gift, received by {to}',
  giftTitle: 'Gift a subscription',
  // {name} is the recipient's name.
  giftNote: 'Recipient: {name}. One month of subscription is paid from your wallet; gifts work only during a stream.',
  giftOffline: 'Subscriptions can be gifted only during a stream.',
  // Button: at most 10 characters.
  giftButton: 'Gift',
  giftDone: 'Gifted. Thank you.',
  // {balance} is the wallet balance with the currency name.
  giftBalance: 'In your wallet: {balance}',
  perMonth: 'a month',
  // Button: at most 14 characters.
  onlyUpgrade: 'Upgrade only',
  // {cost} is the price with the currency name.
  toPay: 'To pay: {cost}.',
  // {cost} is the price with the currency name.
  upgradePart: '{cost} of it upgrades the time already paid.',
  // Button: at most 6 characters.
  buy: 'Buy',
  bought: 'Done, you are subscribed.',
  // {missing} is the amount still missing, with the currency name.
  notEnough: 'You need {missing} more. Top up the wallet with a donation that carries the code.',
  lowerTier: 'Below your tier',
  extendTitle: 'Extend or upgrade',
  tiersTitle: 'Subscription tiers',
  // Button: at most 18 characters.
  openDonatello: 'Open Donatello',
  entryRequests: 'Request minutes',
  entryFilm: 'Film night order',
  entrySticker: 'Sticker',

  // ── The «Request a video» window: a YouTube fragment that plays on stream ──
  requestTitle: 'Video and music requests',
  requestFragmentHint: 'Choose the part you want to show, so a long intro does not eat your minutes. Write the time like 1:30.',
  requestOpenAt: 'Watch from this moment on YouTube',
  // Button: at most 8 characters.
  requestSend: 'Request',
  requestSent: 'Requested. The video plays when its turn comes.',
  // {time} is the viewer's minutes in total (m:ss); {sub} is minutes from the subscription (m:ss); {bought} is minutes bought (m:ss).
  requestTimeLeft: 'Your minutes: {time} ({sub} from the subscription, {bought} bought)',
  requestFree: 'Requests are free on this channel: no minutes are counted.',
  requestBuyTitle: 'Buy more minutes',
  // {minutes} is the number of minutes in one block; {price} is the price of a block; {balance} is the wallet balance.
  requestBuyNote: '{minutes} min cost {price}. In the wallet: {balance}.',
  // Button: at most 6 characters.
  requestBuy: 'Buy',
  requestBought: 'Minutes added.',
  requestBlocks: 'Blocks',
  requestQueue: 'Queue',
  requestQueueEmpty: 'Nothing plays now and the queue is empty.',
  requestPlaying: 'Playing',
  requestNotLive: 'Requests are taken only during a stream.',
  // {time} is the length of the chosen fragment (m:ss).
  requestLength: 'Plays for {time}',
  requestInstant: 'instant',

  // ── The «Cinema» window: ordering a film or an anime ──
  cinemaTitle: 'Film night',
  // Button: at most 6 characters.
  cinemaSearch: 'Search',
  cinemaSearchHint: 'Film or anime title',
  cinemaSearching: 'Searching…',
  cinemaNothing: 'Nothing found. Try another title, for example the English one.',
  // Button: at most 8 characters.
  cinemaOrder: 'Order',
  // {title} is the film's title.
  cinemaOrdered: 'Ordered: {title}. The streamer will see it on the list.',
  // {price} is the price of a film with the currency name.
  cinemaHow: 'Find a film or a full-length anime and order it for a stream. The third subscription tier gives a film a month; without it a film costs {price}.',
  cinemaHowFree: 'Find a film or a full-length anime and order it for a stream. Orders are free.',
  cinemaPlanned: 'Planned',
  cinemaSources: 'Films come from Wikidata, anime from Kitsu: open databases without sign-up. Not every film has a poster.',
  filmAnime: 'anime',

  // ── Chat (viewer page, studio and the separate chat page /chat): messages, the message box, moderation buttons ──
  // {months} is the number of months.
  subscriberBadge: 'Subscriber, months: {months}',
  chat: 'Send a message',
  signInToChat: 'Sign in to chat',
  // Button: at most 9 characters.
  send: 'Send',
  newMessages: 'New messages',
  // Button: at most 10 characters.
  reply: 'Reply',
  replyingTo: 'Replying to',
  // Button: at most 8 characters.
  delete: 'Delete',
  // Button: at most 14 characters.
  timeout: 'Timeout 10 min',
  // Button: at most 8 characters.
  ban: 'Ban',
  banAsk: 'Ban everywhere:',
  // Button: at most 14 characters.
  allowLanguage: 'Allow language',
  // Button: at most 14 characters.
  addFriend: 'Add to friends',
  friendStreamer: 'Channel friend · streamer',
  friendAuthor: 'Channel friend · project author',
  newAchievement: 'New achievement',
  // Button: at most 10 characters.
  rulesAccept: 'I agree',
  chatSettings: 'Chat and appearance settings',
  redeems: 'redeems',
  answersYou: 'Reply to you',
  // {name} is the author of the message being answered.
  replyFrom: 'Reply from {name}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_subscription: 'New subscription: {name}{level}',
  // {count} is a number; {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_subscription_more: '{count}-month subscription: {name}{level}',
  // {name} is the person's name.
  notice_gift: 'Gift subscription from {name}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space; {to} is the recipient's name.
  notice_gift_to: '{name} gifts a subscription{level} to {to}',
  // {name} is the person's name; {count} is a number.
  notice_gift_more: 'Gift subscriptions from {name}: {count}',
  // {name} is the person's name.
  notice_raid: 'Raid from {name}',
  // {name} is the person's name; {count} is a number.
  notice_raid_more: 'Raid from {name}, viewers: {count}',
  // {name} is the person's name.
  notice_announcement: 'Announcement from {name}',
  // {name} is the person's name.
  notice_support: 'Support from {name}',
  // {name} is the person's name; {amount} is the amount with its currency, such as «100 UAH».
  notice_support_more: 'Support from {name}: {amount}',
  notice_support_monthly: 'Monthly support from {name}: {amount}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_membership: 'New channel member: {name}{level}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_milestone: 'Channel anniversary: {name}{level}',
  // {name} is the person's name; {count} is a number; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_milestone_more: '{name}: {count} months on the channel{level}',
  // {name} is the person's name.
  notice_other: 'Channel event: {name}',
  // {name} is the person's name.
  notice_follow: 'New follower: {name}. Thank you!',
  // {old} is the old name; {name} is the person's name.
  notice_rename: '«{old}» is now «{name}»',
  // {sites} is the names of the sites, separated by commas.
  commandHint: 'Chat commands: {commands}',
  commandName: 'name',
  linkNotPicture: 'This link will not become a picture or GIF: the chat shows pictures only from {sites}, so nothing explicit reaches the stream.',
  // Button: at most 14 characters.
  addToMedia: 'Add to media',
  mediaAdded: 'Added to «Media»',
  // Button: at most 17 characters.
  markAiMade: 'Made with AI',
  markDownload: 'Download',
  markFreeDownload: 'Free to download',
  saveSticker: 'Add to favourites',
  // Button in the message menu (В-772): any signed-in viewer reports the message or the sticker to the moderators.
  complain: 'Report',
  complainAsk: 'Report the message from {name} to the moderators?',
  complainSent: 'Report sent to the moderators. Thank you.',
  stickerBanned: 'Sticker banned',
  hidePackForMe: 'Hide this pack for me',
  blockForMe: 'Block for me',
  blockForMeAsk: 'Hide all messages from {name} in your chat? Only you stop seeing them; you can unblock them in «My account».',
  blockedForMe: 'You will not see messages from {name}.',
  blockedByMe: 'Blocked by me',
  blockedByMeHint: 'Their messages are hidden only in your chat in this browser. Nobody is told.',
  unblock: 'Unblock',
  packHiddenForMe: 'A sticker from a pack you hid.',
  showPackAgain: 'Show the pack',
  banSticker: 'Ban sticker',
  banStickerPack: 'Ban sticker set',
  ttsSkip: 'Stop reading aloud',
  banStickerAsk: 'Why ban this sticker? Only moderators see the reason, in the journal. You can leave it empty.',
  banStickerPackAsk: 'Why ban the whole set? Only moderators see the reason, in the journal. You can leave it empty.',
  stickerBansTitle: 'Banned sets',
  stickerBansIntro: 'A sticker or a whole set is banned from a message in the chat. While the ban stands, nobody can send these pictures, add them to a set or take them from the shared sets, and the history shows a note in their place.',
  stickerBansNone: 'No bans.',
  stickerBanPack: 'Set «{name}» ({count})',
  stickerBanOne: 'Sticker «{name}»',
  stickerBanBy: '{actor}, {date}',
  stickerBanLift: 'Lift the ban',
  stickerSavedTitle: 'Added to favourites',
  // {ordinal} is the ordinal word, such as «Second» (see streakOrdinals).
  streakToast: '{ordinal} stream in a row',
  // {points} is the points with their word.
  streakToastPoints: '+{points}',
  // {points} is the points with their word.
  streakToastMilestone: 'Milestone! +{points} in all',
  // Read aloud by screen readers on a clip card in the chat. {title} is the clip's title.
  clipPlay: 'Play the clip «{title}»',
  // A clip card whose video was removed to make room for newer clips.
  clipCardGone: 'This clip is no longer kept on the site.',
  // Button in the actions of a chat message with a clip, for its author: at most 15 characters.
  clipRemove: 'Delete clip',
  // Confirmation before the author deletes a clip. {title} is the clip's title.
  clipRemoveAsk: 'Delete the clip «{title}» with its message? It cannot be brought back.',

  // ── Chat: the roles shown before a name (tooltips of the badges) ──
  badge_subscriber: 'Subscriber',
  badge_vip: 'VIP',
  badge_member: 'Channel member',
  badge_verified: 'Verified channel',
  badge_bot: 'Channel bot',
  badge_follower: 'Follows the channel',

  // ── Chat: the counter under the message box ──
  // {n} is how many characters are left.
  charsLeft: 'Characters left: {n}',
  // {n} is how many characters too many.
  charsOver: 'Characters over the limit: {n}',
  // {max} is the largest number of characters.
  messageTooLong: 'The message is too long: at most {max} characters.',

  // ── Chat: the emoji menu ──
  emoteSearch: 'Search emoji',
  favourites: 'Favourites',
  recent: 'Recent',
  frequent: 'Frequently used',
  menuOthers: 'Others',
  otherEmotes: 'Other',
  addFavourite: 'Add to favourites',
  removeFavourite: 'Remove from favourites',
  noFavourites: 'Your favourite emoji will be here. Point at an emoji and press the star, or right-click it.',
  noEmotes: 'Nothing found.',
  emojiGroup_smileys: 'Smileys and emotion',
  emojiGroup_people: 'People and body',
  emojiGroup_nature: 'Animals and nature',
  emojiGroup_food: 'Food and drink',
  emojiGroup_travel: 'Travel and places',
  emojiGroup_activities: 'Activities',
  emojiGroup_objects: 'Objects',
  emojiGroup_symbols: 'Symbols',
  emojiGroup_flags: 'Flags',
  emotesForSubscribers: 'The channel’s emoji are for subscribers only. Subscribe with the «Subscribe» button.',

  // ── Chat: the sticker and media menu ──
  // Button: at most 8 characters.
  stickers: 'Stickers',
  stickersFree: 'Stickers are free here.',
  stickersIncluded: 'Free with your subscription.',
  // {cost} is the price with the currency name.
  stickerPrice: 'One sticker costs {cost}.',
  stickersOff: 'Stickers are off on this channel.',
  stickersEmpty: 'The streamer has not added any stickers yet.',
  stickersLoading: 'Loading…',
  stickersOfChannel: 'Channel stickers',
  packsEmptyMenu: 'No stickers here yet. Make your own pack with the button below.',
  // Button: at most 11 characters.
  packsMine: 'My packs',
  // Button: at most 5 characters.
  media: 'Media',
  // {sites} is the names of the sites, separated by commas.
  mediaHint: 'Links to GIFs, pictures and videos. Free: nothing is uploaded to the site. Only links from safe sites become pictures: {sites}.',
  mediaPlaceholder: 'https://… a link to a GIF, picture or post',
  // Button: at most 8 characters.
  mediaSave: 'Save',
  mediaSaved: 'Saved. The preview appears in a moment.',
  mediaEmpty: 'Empty for now. Paste a link above, or press a chat message with a link and choose «Add to media».',
  stickersSaved: 'Favourites',
  stickersForSubscribers: 'The channel’s stickers are for subscribers only. Subscribe with the «Subscribe» button.',
  stickersFreeByGoal: 'The fundraising goal is reached: the channel’s stickers are free for everyone.',

  // ── The «My packs» window: a subscriber's own sticker and emoji packs ──
  packsTitle: 'My sticker and emoji packs',
  packsHowTo: 'Make a pack and add PNG, GIF, WebP or JPEG pictures. The site compresses them without graininess: stickers up to 512×512, emoji up to 112×112, animation kept.',
  // {stickers} is stickers used; {maxStickers} is stickers allowed; {emoji} is emoji used; {maxEmoji} is emoji allowed; {used} is megabytes used; {max} is megabytes allowed.
  packsUsage: 'Stickers {stickers} of {maxStickers} · emoji {emoji} of {maxEmoji} · space {used} of {max} MB',
  packNew: 'New pack',
  packName: 'Pack name',
  packNamePlaceholder: 'For example, My cats',
  packKind: 'What the pack holds',
  packKindStickers: 'Stickers',
  packKindEmoji: 'Emoji',
  // Button: at most 8 characters.
  packCreate: 'Create',
  // Button: at most 15 characters.
  packAdd: 'Add pictures',
  packShare: 'Share with other subscribers',
  packShared: 'Other subscribers now see this pack and can add it.',
  packUnshared: 'The pack is yours alone again.',
  // Button: at most 16 characters.
  packDelete: 'Remove the pack',
  // {name} is the pack's name.
  packDeleteConfirm: 'Remove the pack «{name}» with all its pictures? Stickers already sent stay in the chat.',
  packEmpty: 'Empty for now.',
  packWaiting: 'waiting for review',
  // {n} is the number of the picture being uploaded; {total} is how many pictures there are.
  packUploading: 'Adding {n} of {total}…',
  // {n} is how many pictures were added.
  packUploaded: 'Added: {n}.',
  packUploadWaits: 'Some pictures wait for the channel owner to look at them.',
  packUploadFailed: 'The picture could not be added.',
  // {n} is how many people added the pack.
  packAdds: 'Added by: {n}',
  packEmojiHint: 'To use your emoji, write its name between colons in a message, for example :kotyk:.',
  packsAdded: 'Added from others',
  packsCommunity: 'Packs of other subscribers',
  packsCommunityFree: 'Packs of other viewers',
  packShareFree: 'Share with other viewers',
  packSharedFree: 'Other viewers now see this pack and can add it.',
  // Button: at most 11 characters.
  packAddToMine: 'Add to mine',
  packFreeOn: 'Anybody may now download the pictures of this pack and use them freely.',
  packFreeOff: 'The pictures of this pack are protected from downloading again.',
  packDownload: 'Download archive',
  // Button: at most 16 characters.
  packRemoveFromMine: 'Remove from menu',
  // {author} is the pack author's name.
  packBy: 'by {author}',
  // A pack's picture count, after the number: «1 картинка», «3 картинки», «5 картинок».
  packPicturesOne: 'picture',
  packPicturesFew: 'pictures',
  packPicturesMany: 'pictures',
  // Button, shown after a pack was added from a chat card: at most 11 characters.
  packAddedToMine: 'Added',
  // Button: at most 20 characters.
  packCopyLink: 'Copy link',
  packLinkCopied: 'Link copied. In chat it shows the pack with an “Add to mine” button.',
  packAddedFromLink: 'Pack added. It is in your sticker menu now.',
  packsNone: 'None yet.',
  // {n} is how many are saved; {max} is how many can be saved.
  savedTitle: 'Favourites: {n} of {max}',
  savedHowTo: 'Press a sticker in the chat and choose «Add to favourites» to send it again.',

  // ── Chat: the channel points menu (balance, rewards, watch streaks, instant playback, bot commands) ──
  // {amount} is points for an hour of watching, with their word; {chatting} is points for an hour of watching and chatting, with their word.
  pointsPerHour: 'An hour on stream brings ≈ {amount}, ≈ {chatting} when you chat.',
  // {multiplier} is the viewer's multiplier, such as «×2»; {amount} is points for an hour of watching, with their word.
  pointsBoostMine: 'Your subscription gives {multiplier}: ≈ {amount} an hour of watching.',
  // {multiplier} is the largest multiplier, such as «×2».
  pointsBoostBest: 'With a subscription points come faster, up to {multiplier}.',
  noRewards: 'The streamer has not added rewards yet.',
  rewardInput: 'Your text for the streamer',
  rewardPaused: 'This reward is paused for now.',
  redeemFor: 'Redeem for',
  signInToRedeem: 'Sign in to redeem rewards',
  redeemed: 'Redeemed',
  // Button: at most 12 characters.
  botCommands: 'Bot commands',
  commandsHint: 'Press a command and it appears in the chat from you, as if typed.',
  signInToCommand: 'Sign in to send commands.',
  forModerators: 'for moderators',
  commandTakesText: 'then type the rest',
  commandAliases: 'Also',
  // Plural forms of one word: streamsOne, streamsFew, streamsMany (see «Plural forms» at the top). The number stands before the word.
  streamsOne: 'stream',
  streamsFew: 'streams',
  streamsMany: 'streams',
  // {streams} is streams with their word, such as «5 streams» (made from streamsOne/Few/Many).
  streakLine: 'Streak: {streams} in a row',
  streakNone: 'No streak now',
  // {streams} is streams with their word (made from streamsOne/Few/Many).
  streakBest: 'Best: {streams}',
  // {points} is the points with their word, such as «300 points».
  streakNext: 'Next stream in a row: +{points}.',
  // {points} is the points with their word.
  streakStart: 'Points start with the second stream in a row: +{points}.',
  // {streams} is the milestone, streams with their word; {points} is the bonus points with their word; {left} is streams still to go, with their word.
  streakMilestone: 'Milestone at {streams} in a row: +{points} more. To go: {left}.',
  // {need} is minutes of watching needed; {watched} is minutes already watched.
  streakWatchNow: 'This stream counts after {need} min of watching; watched {watched} min.',
  streakCounted: 'This stream is already counted.',
  // {need} is minutes of watching needed.
  streakKeepNext: 'Watch the next stream for at least {need} min to keep the streak.',
  // {need} is minutes of watching needed.
  streakStartNext: 'Watch a stream for at least {need} min to start a streak.',
  streakSignIn: 'Sign in to build a watch streak: streams in a row earn points.',
  streakProgress: 'To the milestone',
  instantTitle: 'Instant playback',
  // {price} is the price of a minute, with its word; {max} is the longest fragment (m:ss).
  instantPrompt: 'A YouTube video or sound plays on stream right away, ahead of the queue. {price} a minute, up to {max}.',
  // {points} is the price with its word.
  instantCost: 'Costs {points}.',
  // {points} is the price as a number.
  instantPlay: 'Play for {points}',
  // {price} is the price as a number.
  instantPerMinute: '{price} a min',
  // {title} is the video's title.
  instantDone: 'Playing on stream: “{title}”',
  instantNotLive: 'Instant playback works only during a stream.',

  // ── Chat: polls and predictions above the messages ──
  pollTitle: 'Poll',
  predictionTitle: 'Prediction',
  // Plural forms of one word: votesOne, votesFew, votesMany (see «Plural forms» at the top). The number stands before the word.
  votesOne: 'vote',
  votesFew: 'votes',
  votesMany: 'votes',
  // Shown after the number of votes. {n}: how many of them came with donations.
  votesDonated: '{n} by donations',
  // Plural forms of one word: peopleOne, peopleFew, peopleMany (see «Plural forms» at the top). The number stands before the word.
  peopleOne: 'person',
  peopleFew: 'people',
  peopleMany: 'people',
  voteSignIn: 'Sign in to vote or bet points.',
  voteEnded: 'The poll is over.',
  voteLater: 'Later',
  voteAnnouncePoll: 'New poll: {question}',
  voteAnnouncePrediction: 'New prediction: {question}',
  voteShow: 'Open',
  voteEndedShort: 'over',
  voteFree: 'Press an answer: the first vote is free.',
  // {cost} is the price of one extra vote, with its word.
  voteExtra: 'You can add votes, {cost} each.',
  voteDone: 'You voted.',
  voteExtraCount: 'How many votes to add',
  betAmount: 'How many points to bet',
  betHow: 'Type an amount and press an outcome. The points of those who lose are split evenly among the winners.',
  betMore: 'You can add to your bet.',
  betLocked: 'Bets are in, waiting for the result.',
  betResolved: 'The result is announced.',
  betCanceled: 'Canceled, points returned.',
  // {amount} is the points the viewer bet; {outcome} is the outcome the viewer chose.
  betMine: 'Your bet: {amount} on «{outcome}».',

  // ── Chat: getting in (the rules, the streamer's form or quiz) for a newcomer ──
  admissionTitle: 'Joining the chat',
  // {n} is the number of this point; {total} is how many points there are.
  admissionPoint: 'Point {n} of {total}',
  admissionAgreePoint: 'I agree with this point',
  // Button: at most 5 characters.
  admissionBack: 'Back',
  admissionAllPoints: 'All rule points',
  admissionAllPointsHint: 'Press a point to read it again.',
  // Button: at most 9 characters.
  admissionSend: 'Send',
  // {list} is the numbers of the points, separated by commas.
  admissionDeclinedNote: 'You did not agree with points {list}. Your request goes to the moderators, who decide whether to let you into the chat.',
  admissionAllAgreed: 'You agreed with every point, so you can write right away.',
  admissionFormIntro: 'The streamer asks you to answer a few questions. The moderators read the form and decide whether to let you into the chat.',
  // Button: at most 16 characters.
  admissionSendForm: 'Send the form',
  admissionOptional: 'optional',
  admissionQuizIntro: 'Answer the test questions to write in the chat.',
  // {count} is how many mistakes are allowed.
  admissionQuizMistakes: 'Mistakes allowed: {count}.',
  // Button: at most 20 characters.
  admissionCheck: 'Check answers',
  admissionPending: 'Your request has been sent. You can write once the moderators accept it. You can read the chat in the meantime.',
  // {count} is how many mistakes were made.
  admissionFailed: 'Test not passed, mistakes: {count}.',
  // {time} is the time of day of the next try.
  admissionRetryAt: 'You can try again at {time}.',
  admissionRetryNow: 'You can try again.',
  admissionLoadFailed: 'Could not load how to join the chat.',

  // ── Chat: a person's card (opens on a click on a name) with moderation tools ──
  ownerBadge: 'Channel owner',
  moderatorBadge: 'Moderator',
  userHandle: 'Mention name',
  userMessages: 'Messages here',
  userPoints: 'Points',
  userPointsAmount: 'How many points',
  userPointsGive: 'Give',
  userPointsTake: 'Take',
  userFirstSeen: 'First seen',
  userLastSeen: 'Last seen',
  userProfile: 'Site profile',
  userAccounts: 'Linked accounts',
  userSanctioned: 'Currently sanctioned',
  reason: 'Reason',
  reasonHint: 'Optional',
  tool_unban: 'Lift sanction',
  tool_warn: 'Warn',
  tool_add_moderator: 'Make moderator',
  tool_remove_moderator: 'Remove moderator',
  tool_add_vip: 'Make VIP',
  tool_remove_vip: 'Remove VIP',
  tool_shoutout: 'Recommend channel',
  tool_add_site_moderator: 'Make site moderator',
  tool_remove_site_moderator: 'Remove site moderator',
  tool_add_site_vip: 'Make site VIP',
  tool_remove_site_vip: 'Remove site VIP',
  blocked_no_right: 'You do not have this right.',
  blocked_bot_missing: 'The bot for this platform is not connected.',
  blocked_channel_missing: 'Connect your channel account first.',
  blocked_relink: 'Connect the account again to grant the new permission.',
  blocked_no_broadcast: 'Works only during a YouTube broadcast.',
  blocked_protected: 'This person cannot be targeted.',
  blocked_no_profile: 'This person has not signed in to the site.',

  // ── Chat, for moderators: the «Chat requests» queue ──
  admissionQueueHint: 'People who want to write in the chat. Read the form or the points they did not agree with, and decide.',
  admissionQueueEmpty: 'No new requests.',
  // Button: at most 9 characters.
  admissionAdmit: 'Let in',
  // Button: at most 9 characters.
  admissionReject: 'Decline',
  admissionRejectHint: 'The person can send the request again',
  // Button: at most 12 characters.
  admissionRefuse: 'Keep out',
  // Button: at most 19 characters.
  admissionRefuseConfirm: 'Really keep out?',
  // Button: at most 21 characters.
  admissionRetry: 'Give another try',
  admissionDeclinedPoints: 'Did not agree with',
  // {count} is how many mistakes were made.
  admissionMistakes: 'Mistakes in the test: {count}',
  admission_mode_rules: 'Rules',
  admission_mode_rule_points: 'Rule points',
  admission_mode_form: 'Form',
  admission_mode_quiz: 'Test',
  admission_status_pending: 'Waiting',
  admission_status_admitted: 'Let in',
  admission_status_rejected: 'Declined',
  admission_status_failed: 'Test not passed',
  admission_status_refused: 'Kept out',

  // ── Chat, for moderators: the «Removed by the filter» queue ──
  filterQueueHint: 'Messages the filter took down. Read them and decide: ban, timeout, immunity or dismiss.',
  filterQueueEmpty: 'Nothing new here.',
  filterQueueShowDecided: 'Show decided ones',
  filterReasonWords: 'Words',
  filterReasonLanguage: 'muscovite language',
  // Button: at most 8 characters.
  filterImmunity: 'Immunity',
  filterImmunityHint: 'This filter will leave the author alone from now on.',
  filterImmune: 'immune',
  // Button: at most 10 characters.
  filterDismiss: 'Dismiss',
  filterDecided: 'Decided',
  // Button: at most 15 characters.
  filterBanConfirm: 'Really ban?',
  decision_ban: 'ban',
  decision_timeout: 'timeout',
  decision_immunity: 'immunity',
  decision_dismiss: 'dismissed',
  decision_deleted: 'message deleted',
  filterReasonComplaint: 'Complaint',

  // ── Chat, for moderators: the «Looks like ban evasion» queue ──
  banEvasionHint: 'A new account signed in from a browser that a banned account used before. The site banned an ordinary account at once, but not the owner or a moderator. If it really is another person (one computer for a family, for example), unban: the site will not ban this pair again.',
  banEvasionEmpty: 'No new matches.',
  // {person} is the name of the new account; {banned} is the name of the banned account.
  banEvasionWhy: 'The account «{person}» signed in from the same browser as the banned account «{banned}».',
  banEvasionBanned: 'The site has already banned this account automatically.',
  banEvasionLifted: 'The automatic ban was lifted.',
  banEvasionStaff: 'This is the owner or a moderator: such accounts are never banned automatically, this is only a notice.',
  // Button: at most 12 characters.
  banEvasionKeep: 'Keep the ban',
  // Button: at most 29 characters.
  banEvasionRelease: 'Another person, unban',
  banEvasionReleaseHint: 'The ban is lifted, and the site will not ban this pair again',
  // Button: at most 9 characters.
  banEvasionAck: 'Got it',
  banEvasionOpen: 'Waiting for a decision',
  banEvasionKept: 'Ban kept',
  banEvasionReleased: 'Unbanned',

  // ── On-screen alerts for OBS (/alerts) ──
  alertsDemo: 'Alert preview: this is how they will look in OBS.',

  // ── The «Appearance» window ──
  asStreamer: 'As the streamer set it',

  // ── Settings and studio: «Thanks for a follow» (the bot thanks new followers) ──
  followThanksTitle: 'Thanks for a follow',
  followThanksIntro: 'The bot thanks new followers from Twitch and this site in the Twitch and YouTube chats that the chat is relayed to. It first checks the name for slurs, disguised ones included. A name that fails the check is never written, so the platform does not ban the bot’s account. YouTube does not report new subscribers in the live chat.',
  followThanksEnabled: 'Thank followers on Twitch and YouTube',
  followThanksTemplate: 'Thanks with the name',
  // Keep {name} and {нік} exactly as they are: the streamer types them into the bot's message.
  followThanksTemplateHint: '{name} or {нік} is the follower’s name.',
  followThanksHidden: 'Thanks without the name',
  followThanksHiddenHint: 'Used when the name fails the check. The name is never put in.',
  followThanksWave: 'Thanks to several followers at once',
  // Keep {names} and {ніки} exactly as they are: the streamer types them into the bot's message.
  followThanksWaveHint: 'After a follow the bot waits for 5 quiet seconds (20 seconds at most) and thanks everyone who followed in that time in one message. {names} or {ніки} is their names, separated by commas. A long list is split into several messages.',
  followThanksOthers: 'End of the list in place of hidden names',
  // Keep {count} and {кількість} exactly as they are: the streamer types them into the bot's message.
  followThanksOthersHint: '{count} or {кількість} is how many names are left out of the list: they failed the check, or the wave is longer than 60 names.',
  // Button: at most 18 characters.
  followThanksReset: 'Reset to defaults',

  // ── Studio: «Hidden names» (follows the bot thanked without the name, and why) ──
  recentStreams: 'Recent streams',
  chatSearchTitle: 'Search the chat',
  chatSearchHint: 'A word or a name',
  chatSearchButton: 'Find',
  chatSearchPerson: 'Messages of this person',
  chatSearchOlder: 'Look further back',
  chatSearchUntil: 'Looked through the chat back to {time}.',
  chatSearchEnd: 'That is everything the chat has.',
  chatSearchNothing: 'Nothing found.',
  chatSearchHidden: 'hidden',
  hiddenNamesTitle: 'Hidden names',
  hiddenNamesHint: 'Follows the bot thanked without the name. The name itself is not shown here: in the chat this person appears under a stand-in name.',
  hiddenNameMark: 'name hidden',
  hiddenName_racial: 'racial slur',
  hiddenName_anti_ukrainian: 'anti-Ukrainian slur',
  hiddenName_homophobic: 'homophobic slur',
  hiddenName_ableist: 'ableist slur',
  hiddenName_self_harm: 'call to self-harm',
  hiddenName_nazi: 'Nazi words or numbers',
  hiddenNameEmpty: 'empty name',
  hiddenNameChannel: 'channel rule',

  // ── Creator's panel and the setup wizard: «Manually» panels and «Copy a description for AI» (В-757, В-758) ──
  // Button that opens the manual setup of one card or step (a disclosure). Button: at most 8 characters.
  manual: 'Manually',
  // Heading of the panel the «Manually» button opens.
  manualTitle: 'Manual setup',
  // Headings of the parts of that panel.
  manualDid: 'What the easy way set up',
  manualFiles: 'Files',
  manualCommands: 'Commands',
  manualServices: 'Programs and services',
  manualState: 'State now',
  manualChecks: 'Checks',
  manualChange: 'Change it by hand',
  // Button next to a command or a path. Button: at most 10 characters.
  manualCopy: 'Copy',
  // Labels of check results in the wizard, the panel and the AI description. At most 13 characters.
  checkOk: 'OK',
  checkWarn: 'Attention',
  checkBad: 'Action needed',
  checkNote: 'Note',
  // Button next to an error or a failed check; it opens the description to copy. Button: at most 26 characters.
  aiCopy: 'Copy a description for AI',
  aiPreparing: 'Preparing the description…',
  // Above the description, before it is copied.
  aiShown: 'This is the whole text that will be copied. Your server has already removed tokens, keys, passwords, cookies, IP addresses and e-mail addresses. The text is sent nowhere: you choose where to paste it.',
  // Checkbox: the site's domain is removed from the description too.
  aiHideDomain: "Remove the site's domain too",
  // Button: at most 16 characters.
  aiCopyText: 'Copy the text',
  aiCopyFailed: 'The browser did not allow copying. Select the text above and press Ctrl+C.',
  // {error} is the server's message.
  aiFailed: 'The server could not prepare the description: {error}',
  // Written in the description in place of removed pieces. Keep the square brackets.
  aiHiddenSecret: '[secret removed]',
  aiHiddenAddress: '[address removed]',
  aiHiddenEmail: '[e-mail removed]',
  aiHiddenDomain: '[domain removed]',
  // The description for an AI assistant starts with this paragraph. The lines after it start with the labels below and a colon.
  aiIntro: 'Help me sort out a problem with my self-hosted live-streaming server for Linux (its version is in the "Versions" line below): a Rust server behind Caddy (HTTPS), video from OBS over WHIP and to viewers over WebRTC on one UDP port. I am not an administrator: explain in plain words, one step at a time, and before each command say what it does and how to undo it. Some values below were removed for safety; do not ask me to send them.',
  aiPlace: 'Where',
  aiDoing: 'What I am trying to do',
  aiExpected: 'What should happen',
  aiHappened: 'What happens instead',
  aiChecks: 'Check results',
  aiLog: 'Log excerpt',
  aiBrowser: 'Browser',
  aiVersions: 'Versions',
  // The last line of the description.
  aiAsk: 'Explain what the problem most likely is and what to do first.',

  // ── Creator's panel, «Domain and network»: how viewers reach the site ──
  // Where a problem is, in the AI description. {card} is the card's title.
  netPlace: "Creator's panel → Domain and network → {card}",
  // Card title.
  netPathTitle: 'How viewers reach the site',
  // The path visitors take, as chosen in the setup wizard.
  netPath_direct: 'Directly: viewers connect to this computer through Caddy.',
  netPath_dynamic_dns: 'Directly, with dynamic DNS: the server updates the domain record itself when the provider hands out a new address.',
  netPath_vps_relay: "Through your VPS: viewers connect to the VPS, and it forwards the site and the video to this computer over a WireGuard tunnel without hiding viewers' addresses.",
  netPath_cloudflare_tunnel: 'Through Cloudflare Tunnel: the site, the chat and requests from OBS go through Cloudflare, and viewers see a note about it at the bottom of the page.',
  netPathNote: 'The path is chosen in the setup wizard (the card above). The guide «Streaming without a static IP address» explains what to choose when the provider gives no static address.',
  // Rows of the «Manually» panels: a label, then the value.
  netDomain: 'Domain',
  netHttpsPort: 'HTTPS port',
  netAppAddress: 'Server address (this computer only)',
  netMediaPort: 'UDP port for video',
  netDataDir: 'Data folder',
  netState: 'State',
  netDetail: 'Details',
  netChanged: 'Changed',
  // {port} is the HTTPS port.
  netCaddyUp: 'Caddy answers on port {port} of this computer.',
  netCaddyDown: 'Nothing answers on port {port} of this computer: Caddy is not running, or it listens on another port.',
  // {caddyfile} is the path of Caddy's settings file.
  netDirectChange: 'To change the domain or the ports, run the setup wizard again (the first command): it rewrites the settings and the Caddy site block. By hand: change base_url, bind and udp_bind under [media] in the settings file config.toml, then the site block in {caddyfile}, and restart the server and Caddy.',
  netDirectDoing: 'Serving the site from this computer through Caddy.',
  netDirectExpected: 'Caddy answers on the HTTPS port.',
  // States of Cloudflare Tunnel's connector.
  netTunnel_no_token: 'There is no tunnel token. Run the setup wizard and paste the command from the Cloudflare panel.',
  netTunnel_not_installed: 'The cloudflared program is not installed. Install the package: sudo pacman -S cloudflared',
  netTunnel_starting: 'cloudflared is running; the connection to Cloudflare is still being set up.',
  netTunnel_connected: 'The tunnel is connected to Cloudflare.',
  netTunnel_stopped: 'cloudflared stopped. The server will start it again within a few minutes.',
  // {when} is a date and time.
  netSince: 'The state changed {when}.',
  netTunnelService: 'Service URL of the route in Cloudflare',
  netTokenFile: 'Token, stored encrypted',
  netTunnelRuns: 'The server runs this command and passes the token in the TUNNEL_TOKEN environment variable:',
  // {service} is the local address Cloudflare delivers visitors to.
  netTunnelChange: "To replace the token, run the setup wizard again and paste the new command from Cloudflare. In Cloudflare's panel the route's Service URL must be {service}.",
  netTunnelDoing: 'Keeping the site reachable through Cloudflare Tunnel.',
  netTunnelExpected: 'The tunnel is connected to Cloudflare.',
  // Card title.
  netDyndnsTitle: 'Dynamic DNS',
  // States of the dynamic DNS updater.
  netDyndns_no_token: 'There is no token of the DNS service. Run the setup wizard and paste it.',
  netDyndns_waiting: 'The first address check is still running.',
  netDyndns_current: "The domain record points to this connection's current address.",
  netDyndns_no_public_address: "The router got the provider's internal address (CGNAT): it cannot be reached from outside, wherever the record points. Cloudflare Tunnel or your own VPS helps (the guide «Streaming without a static IP address»).",
  netDyndns_failed: 'The domain record could not be updated.',
  // {address} is this connection's external address.
  netDyndnsAddress: 'External address: {address}.',
  // {domain} is the site's domain, {minutes} a number, {when} a date and time.
  netDyndnsChecked: 'The address for the A record of {domain} is checked every {minutes} minutes, and at once after the internet was away; last check {when}.',
  netDyndnsVideo: 'Video follows the new address by itself, without a restart. Viewers who were watching connect again.',
  netExternalAddress: 'External address',
  netDyndnsService: 'DNS service',
  netDyndnsRecord: 'Record',
  netDyndnsEvery: 'Check interval, minutes',
  // {domain} is the site's domain.
  netDyndnsChange: "By hand: in the DNS service's panel set the A record of {domain} to this connection's external address, as DNS only, without a proxy. At the next check the server keeps it up to date again.",
  netDyndnsDoing: 'Keeping the domain record pointed at this connection with dynamic DNS.',
  netDyndnsExpected: "The domain record points to this connection's current address.",
  // Card title.
  netVpsTitle: 'Tunnel to the VPS',
  netVpsUp: 'The WireGuard tunnel to the VPS is up.',
  netVpsDown: 'There is no tunnel to the VPS: viewers cannot reach the site. On this computer, run the command the wizard showed (the first command in «Manually»). It also installs the service that brings the tunnel up after a restart.',
  // {address} is the VPS's public address.
  netVpsAddress: 'Video is announced at the VPS address {address}.',
  netVpsPorts: "If the site does not open from outside, check that the script from the wizard was run on the VPS and that the VPS provider's panel opens TCP 80 and 443, the video port (UDP and TCP) and UDP 51820.",
  netVpsAddressLabel: 'VPS address',
  netVpsInterface: 'WireGuard interface',
  netVpsPort: 'WireGuard port (UDP)',
  netVpsChange: 'To move to another VPS, run the setup wizard again with its address: it writes new files and a new script for the VPS. The last two commands check the tunnel by hand.',
  netVpsDoing: 'Reaching the site through my own VPS over a WireGuard tunnel.',
  netVpsExpected: 'The WireGuard tunnel to the VPS is up.',

  // ── Setup wizard (syrnykcast setup): «Manually» panels and the AI description ──
  // {step} is the step's heading.
  wizardPlace: 'Setup wizard (syrnykcast setup) → {step}',
  // Headings of the wizard's steps, as on the page.
  wizardStepWhere: '1. Where the site will run',
  wizardStepChecks: '2. Check results',
  wizardStepApply: '3. Applying',
  wizardChecksDoing: 'Checking my settings in the setup wizard.',
  wizardChecksExpected: 'Every check passes.',
  // {title} is the check's title.
  wizardCheckHappened: 'The check «{title}» did not pass.',
  wizardApplyDoing: 'Applying the settings for Caddy and the firewall with administrator rights.',
  wizardApplyExpected: 'Every step is done.',
  wizardErrorDoing: 'Using the setup wizard.',
  wizardErrorExpected: 'The wizard completes the action.',
  wizardConfigFile: 'Settings file',
  wizardWhereChange: 'The fields above are the manual way: the wizard writes them into the settings file (first path). You can also edit that file in a text editor and press «Check» to see the result.',
  wizardApplyChange: 'The wizard writes the settings and the network plan (the files above), then runs the command with administrator rights: it adds the site block to Caddy and opens the ports in the firewall. By hand: check the files and run the command in a terminal; its output names the step that failed.',

  // ── Settings and studio: «Protection from a raid» (В-772) ──
  shieldTitle: 'Protection from a raid',
  shieldIntro: 'Switches against a raid of trolls. All of them start off, and they never stop moderators or you.',
  shieldStickers: 'Stickers from one person per minute',
  shieldStickersHint: '0 means no limit, 60 at most.',
  shieldTextOnly: 'Text and emoji only: stickers are off',
  shieldNewcomer: 'Newcomer threshold, minutes',
  shieldNewcomerHint: 'For this long after first signing in to the site, a person may write but sends no stickers and no links. 0 turns it off, 43200 (30 days) at most.',
  shieldRaidOn: 'Raid protection is on',
  shieldRaidMinutes: 'While it is on, only people on the site for at least this many minutes write',
  shieldRaidMinutesHint: '1440 (one day) by default: raiders usually make their accounts minutes before a raid. Stickers and links are off for everybody while it is on.',
  // Button: at most 15 characters.
  shieldSave: 'Save protection',
  shieldRaidIntro: 'One press: only people who joined the site long ago may write, and stickers and links are switched off. The bot says so in the chat. The same press brings the usual chat back.',
  // Button: at most 23 characters.
  shieldRaidStart: 'Turn on raid protection',
  // Button: at most 24 characters.
  shieldRaidStop: 'Turn off raid protection',
  // {hours} is how many hours a person must have been on the site to write.
  shieldRaidStateOn: 'On: only people on the site for at least {hours} h write; stickers and links are off.',
  shieldRaidStateOff: 'Off: the chat works as usual.',

  // ── Recordings page (/recordings): the player of past streams ──
  recTitle: 'Stream recordings',
  clipsTitle: 'Clips',
  clipsMore: 'Show more',
  clipsNone: 'No clips yet. Viewers keep them from the stream or a recording with the «Clip» button or the !кліп command in the chat.',
  clipsPlay: 'Play the clip «{title}»',
  clipsLink: 'Clips',
  recBack: 'Back to the stream',
  recEmpty: 'No recordings yet.',
  recFailed: 'Recordings did not load. Reload the page.',
  recWatch: 'Watch',
  recPlay: 'Play',
  recPause: 'Pause',
  recMute: 'Mute',
  recUnmute: 'Unmute',
  recFull: 'Full screen',
  recKeys: 'Keys: K or the space bar plays and pauses, J and L or the arrows go 10 s back and forward, M mutes, F fills the screen.',
  recSeek: 'Position in the recording',
  recNoParts: 'This recording has no finished part.',
  recUnplayable: 'This browser does not play the recording. Try another browser.',
  recUntitled: 'Untitled stream',
  recUpscale: 'Sharper enlargement',
  recClip: 'Clip',
  recChat: 'Stream chat',
  recChapters: 'Chapters',
  recChaptersCopy: 'Copy the list',
  recChapterStart: 'Beginning',
  recChapterNoGame: 'No game',
  recChapterMoment: 'Marked moment',
  momentTitle: 'Chapters of the recording',
  momentIntro: 'A marked moment becomes a chapter of the recording of this stream, and viewers go there with one press. A new game begins a chapter by itself. /marker in the chat of the site does the same.',
  rehearsalTitle: 'Rehearsal',
  rehearsalSign: 'REHEARSAL',
  rehearsalIntro: 'Check the picture and the sound from OBS before you start. Only you and the editors see a rehearsal: the site tells viewers that there is no stream, no notifications go out, nothing is recorded and nothing goes to other platforms.',
  rehearsalWaits: 'On. Start streaming in OBS: only you and the editors will see it. If OBS does not come, the rehearsal turns itself off: {time}.',
  rehearsalLive: 'OBS is sending, and only you and the editors see it. When all is well, open the stream to everyone: OBS keeps running. To finish without viewers, stop streaming in OBS.',
  rehearsalBegin: 'Turn on a rehearsal',
  rehearsalEnd: 'Turn off',
  rehearsalLook: 'Show the picture',
  rehearsalHide: 'Hide the picture',
  rehearsalOpen: 'Start for everyone',
  rehearsalOpenAsk: 'Start the stream for everyone? Viewers will see it at once and get notifications.',
  rehearsalQuality: 'Picture quality',
  rehearsalStrongest: 'Best',
  obsTitle: 'OBS did not connect',
  obsWrongKey: 'At {time} OBS or another program named a wrong stream key. If it was you, copy the key from the site again and paste it into the “Bearer Token” field of OBS without spaces. If it was not you, there is nothing to do: nobody starts a stream without the right key.',
  obsNoVideo: 'At {time} OBS connected to the site with the right key, but the video did not reach the server: UDP port {port} is closed on the way.',
  obsNoVideoFix: 'Open UDP {port} in the firewall of the server, and if the server is at home, forward this port on the router. OBS on the same computer or in the same network sends the video to this port too. To check the port, open /check on a phone without Wi-Fi.',
  obsNoHandshake: 'At {time} OBS connected with the right key and its data reaches the server, but the encrypted connection was not made.',
  obsNoHandshakeFix: 'Start streaming in OBS again. If that does not help, update OBS: version 30 or newer is needed. An antivirus, a VPN or a program that changes network packets may also be in the way: turn it off while you check.',
  obsPlace: 'The studio, a stream from OBS to the SyrnykCast server over WHIP',
  obsDoing: 'starting the stream with “Start Streaming” in OBS',
  obsExpected: 'the stream begins on the site',
  momentName: 'What happened (may be left empty)',
  momentExample: 'For example: first win',
  momentMark: 'Mark the moment',
  momentMarked: 'Marked: {time}.',
  momentMarkedAs: 'Marked: {time}, {name}.',
  momentUndo: 'Take the mark back',
  momentTakenBack: 'The mark is taken back.',
  recUpscaleNote: "Sharper enlargement: a smaller recording is enlarged to the size of the screen with sharpening on your device's graphics card (the AMD FSR 1 approach). It adds no real detail: the recording does not have it.",

  // ── Creator's panel: «Stream recordings» card (recordings, the last minutes in memory, clips in the chat) ──
  recAdminTitle: 'Stream recordings',
  recAdminLoading: 'Loading…',
  recAdminIntro: "The server records every stream, and viewers watch the recordings later on the «Stream recordings» page and can jump anywhere in them. Recordings are kept on this computer's disk; the site removes old ones by itself.",
  recAdminOpen: 'Open the recordings page',
  recAdminNoFfmpeg: 'Recordings need FFmpeg, which was not found on this computer. Install it with one of these commands and reload the page (the SyrnykCast container already has FFmpeg):',
  recAdminEnabled: 'Record every stream',
  recAdminShowChat: 'Show the stream chat beside the recording',
  recAdminShowChatHint: 'Messages appear at the moment of the recording when they were written, and everybody who sees the recording sees them. Deleted and hidden ones are not there. When the chat gets older than the time you keep it, it is gone beside the recording too.',
  recAdminDays: 'Keep for days',
  recAdminDaysHint: '0 keeps them while there is space.',
  recAdminMaxGb: 'All recordings together, at most GB',
  recAdminMaxGbHint: 'When recordings take more, the oldest are removed.',
  recAdminMinFree: 'Keep free on the disk, GB',
  recAdminMinFreeHint: 'Recording and new clips stop before free space falls below this; the stream goes on.',
  recAdminQuality: 'Recording quality',
  recAdminVideo: 'Video',
  recAdminCopyVideo: 'As streamed, without re-encoding (best quality, no load on the processor)',
  recAdminHeight: 'Resolution',
  recAdminHeightSame: 'As streamed',
  recAdminFps: 'Frames per second',
  recAdminFpsSame: 'As streamed',
  recAdminVideoKbps: 'Video bitrate, kbit/s',
  recAdminVideoKbpsHint: 'Higher means a better picture and bigger files.',
  recAdminAudio: 'Sound',
  recAdminCopyAudio: 'As streamed, without re-encoding (Opus)',
  recAdminAudioKbps: 'Sound bitrate, kbit/s',
  recAdminAudioNote: 'Sound cannot get better than what OBS sends: 320 kbit/s only makes sense if OBS sends sound of that quality.',
  recAdminCpuNote: 'Re-encoding on the processor takes up to two cores. If the computer cannot keep up, the recording has gaps and the stream is not affected.',
  recAdminH265Note: 'H.265 takes less space, but Firefox does not play it on every computer.',
  recAdminAv1Note: 'AV1 makes the smallest files and plays in current browsers, but encoding it on the processor is slow.',
  recAdminCpu: 'processor',
  recAdminNvidia: 'NVIDIA graphics card',
  recAdminIntel: 'Intel Quick Sync',
  recAdminVaapi: 'graphics card through VA-API (AMD, Intel)',
  recAdminSave: 'Save',
  recAdminSaved: 'Saved.',
  recAdminBuffer: 'Last minutes in memory',
  recAdminBufferOff: 'Off',
  // {n} is a number of minutes, such as «1,5».
  recAdminBufferMinutes: '{n} min',
  recAdminBufferHint: "The server keeps the last minutes of the stream in memory at the stream's own quality, without re-encoding and without writing to the disk. Viewers make clips from them and go back in the stream even without recordings; with recordings these minutes play at full quality.",
  // {kbps} is a bitrate with its unit, such as «6 Mbit/s».
  // {mb} is a number of megabytes.
  recAdminBufferMemory: 'Takes ≈ {mb} MB of memory ({kbps}).',
  // {mb} is a number of megabytes.
  recAdminBufferMemoryTypical: 'Takes ≈ {mb} MB of memory for a typical 6 Mbit/s stream; a closer estimate appears during a stream.',
  // {height} is the picture height in pixels, such as 1080.
  // {mb} is a number of megabytes.
  // {seconds} is a number of seconds.
  recAdminBufferHeld: 'Now in memory: {seconds} s of the stream ({height}p), {mb} MB.',
  // {words} is FFmpeg's own message, in English.
  recAdminBufferProblem: 'The last minutes are not kept. FFmpeg says: {words}',
  recAdminClipsTitle: 'Clips in the chat',
  // {count} is a number of clips.
  // {gb} is a number of gigabytes.
  recAdminClipsNow: 'Clips in the chat now: {count}, {gb} GB together.',
  recAdminClipsGb: 'All clips in the chat together, at most GB',
  recAdminClipsGbHint: 'When clips take more, the oldest are removed, and their cards in the chat say the clip is gone.',
  recAdminClipsPerDay: 'Clips in the chat from one person a day',
  recAdminClipsPerDayHint: '0 sets no limit. Moderators and you are not limited.',
  recAdminClipLength: 'Longest clip',
  recAdminClipLengthHint: 'Viewers choose a clip length up to this limit. A clip longer than a minute cannot be made taller: that would keep the processor busy for too long. The !clip command in the Twitch chat makes clips of up to a minute.',
  // {gb} is a number of gigabytes.
  // {kbps} is a bitrate with its unit, such as «6 Mbit/s».
  recAdminHour: 'One hour of recording ≈ {gb} GB ({kbps}).',
  recAdminHourCopy: 'The recording keeps the stream as it is, so it takes as much as OBS sends. The estimate appears during a stream; a typical 1080p60 stream (6 Mbit/s) takes about 2.8 GB an hour.',
  // {count} is a number of recordings.
  // {free} is a number of gigabytes.
  // {used} is a number of gigabytes.
  recAdminRoom: 'Free on the disk: {free} GB. Recordings take {used} GB ({count}).',
  // {hours} is a number of hours.
  recAdminFits: 'The space is enough for about {hours} h of recording.',
  // {size} is the picture size, such as «1920×1080».
  recAdminRecording: 'Recording ({size}).',
  recAdminWaiting: 'Recording starts with the next stream.',
  recAdminOff: 'Recordings are off.',
  // {count} is a number of gaps.
  recAdminSkipped: 'The computer could not keep up: {count} gaps.',
  recAdminStoppedFreeSpace: 'Recording stopped: free space on the disk fell below your limit. Delete recordings you do not need or lower the limit.',
  recAdminStoppedSpaceUsed: 'Recording stopped: recordings took all the space you gave them. Raise the limit or take «Keep» off old recordings.',
  recAdminStoppedNotH264: 'Recording stopped: OBS sends video that is not H.264, and the recording takes only H.264 (even when it re-encodes). Choose an H.264 encoder in OBS (x264, NVENC H.264 or another H.264 one).',
  recAdminStoppedNoFfmpeg: 'Recording did not start: FFmpeg did not start.',
  recAdminStoppedFailed: 'FFmpeg stopped while recording. Most often the chosen graphics card encoder does not work on this computer: choose the processor or «As streamed». FFmpeg said:',
  recAdminList: 'Recordings',
  recAdminEmpty: 'No recordings yet.',
  recAdminKeep: 'Keep forever',
  recAdminKeepHint: 'The site never removes such a recording by itself.',
  recAdminRemove: 'Delete',
  // {title} is the stream's title.
  recAdminConfirm: 'Delete the recording «{title}» forever? It cannot be brought back.',
  recAdminRemoved: 'Recording deleted.',
  recAdminUntitled: 'Untitled stream',
  // The unit after a size, as in «2,8 ГБ».
  recAdminGigabytes: 'GB',
  recAdminMegabytes: 'MB',
  recAdminWhole: 'As one file',
  recAdminWholeHint: '“As one file” joins a recording for an editor or YouTube: the video unchanged, the sound AAC. The copy waits for you for a day, and the recording itself stays.',
  recAdminWholeMaking: 'Making the file: {percent}%',
  recAdminWholeStop: 'Cancel',
  recAdminWholeReady: 'Download ({size})',
  recAdminWholeUntil: 'waits until {time}',
  recAdminWholeRemove: 'Remove the file',
  // «Вручну» and «Скопіювати опис для ШІ» of the recordings card (В-757, В-758)
  recAdminMFolder: "Recordings folder",
  recAdminMEnabled: "Recordings",
  recAdminMOn: "on",
  recAdminMOff: "off",
  recAdminMVideo: "Video in the recording",
  recAdminMCopy: "as streamed, without re-encoding",
  recAdminMAudio: "Sound in the recording",
  recAdminMKeep: "Keep",
  recAdminMKeepDays: "{n} days",
  recAdminMKeepSpace: "while there is space",
  recAdminMLimits: "Limits",
  recAdminMLimitsText: "all recordings up to {max} GB, keep {free} GB free",
  recAdminMBuffer: "Last minutes in memory",
  recAdminMFfmpeg: "FFmpeg",
  recAdminMState: "Recording",
  recAdminMFree: "Free on the disk",
  recAdminMUsed: "Recordings take",
  recAdminMFfmpegOk: "FFmpeg starts.",
  recAdminMFfmpegBad: "FFmpeg does not start, so nothing is recorded.",
  recAdminMChange1: "The first command lists the encoders the server's FFmpeg knows. The second shows how much the recordings take, the third how much room is left on the disk.",
  recAdminMChange2: "Each recording is one file in the recordings folder. Delete recordings with the Delete button below: the site then removes both the file and its line in the list. A file erased by hand stays in the list with no video.",
  recAdminMChange3: "The recordings folder is inside the site's data folder (the data_dir line of the settings file). To keep recordings on another disk, move the whole data folder (the «Moving the site» section), change data_dir and restart SyrnykCast.",
  recAdminMChange4: "The path to FFmpeg is the ffmpeg line of the [media] section. Restart SyrnykCast after changing it.",
  recAdminAiPlace: "Creator's panel → Stream → Stream recordings",
  recAdminAiDoing: "The SyrnykCast server records the stream with FFmpeg into a folder on the disk.",
  recAdminAiExpected: "Every stream is recorded and appears on the «Stream recordings» page.",

  // ── Chat, studio and moderators: suspicious and blocked links, allowed and blocked domains ──
  linkSuspicious: 'Suspicious link',
  linkBlocked: 'Blocked link',
  linkWhy: 'It does not open because:',
  // {domain} is a site address, such as «reddit.com».
  linkLooksLike: 'the address looks like {domain}, but it is a different site: scammers change a letter or two',
  linkMixedScripts: 'the name mixes letters of different alphabets, such as Latin and Cyrillic',
  linkPunycode: 'the name is written in xn-- code, which can hide look-alike letters',
  linkIpAddress: 'an IP address instead of a site name',
  linkCredentials: 'a name or password stands before the address, which hides where the link leads',
  linkDisguised: 'the address is written to hide the real site',
  // {scheme} is the start of the link, such as «javascript».
  linkScheme: 'a «{scheme}:» link runs code or opens a file instead of a page',
  linkShortener: 'a short link hides the real address',
  linkBlockedDomain: "the site's owner blocked this domain",
  // {reason} is the list's own reason for blocking the site.
  linkListedReason: 'the site is on the list of blocked sites that comes with the program. Reason: {reason}',
  linkQueueReason: 'Suspicious link',
  // {domain} is a site address, such as «reddit.com».
  linkAllowDomain: 'Allow {domain}',
  // {domain} is a site address, such as «reddit.com».
  linkBlockDomain: 'Block {domain}',
  linkDomainAdded: 'Lists updated.',
  linkListsTitle: 'Allowed and blocked domains',
  linkListsHint: 'Links to allowed domains open at once, without the warning page. Links to blocked domains never open. One domain per line; subdomains count too.',
  linkAllowed: 'Allowed',
  linkBlockedList: 'Blocked',
  linkSave: 'Save lists',
  // {known} is a number of sites.
  // {shorteners} is a number of services.
  linkBuiltIn: 'The site recognizes imitations of {known} well-known sites and {shorteners} link shorteners by itself; it sends nothing anywhere.',
  // {count} is a number of sites.
  linkProjectTitle: 'List of blocked sites that comes with the program: {count}',
  linkProjectHint: 'The project keeps this list, and it changes only with a new version of the program. Links to these sites do not open, and the app neither shows them in the streamer list nor lets anyone add them. The list cannot be switched off.',
  linkProjectEmpty: 'The list is empty in this version of the program.',
  // {key} is the start of the key that signs the list.
  linkProjectKey: 'key {key}…',
  linkListedPlain: 'the site is on the list of blocked sites that comes with the program',

  // ── Setup wizard: the page, its steps and messages (В-744) ──
  // {url} is a local address; {https} and {media} are port numbers; {folder} is a path; {site} is the site's address.
  wzTitle: 'SyrnykCast setup',
  wzHelp: 'Help',
  wzHeading: 'Server setup',
  wzWhere: '1. Where the site will run',
  wzModeDomain: 'With your own domain, for viewers on the internet',
  wzModeCloudflare: 'With your own domain through Cloudflare Tunnel, when the provider gives no public IP address',
  wzModeVps: 'With your own domain through your own VPS, when the provider gives no public IP address: everything, video included',
  wzModeLocal: 'Only on this computer, to try it out',
  wzDomain: 'Domain',
  wzDomainHint: 'For example stream.example.ua. You can paste a full address with https:// too: the wizard removes the rest itself.',
  wzDyndnsOn: "My public IP address changes: let the server update the domain's record itself (dynamic DNS)",
  wzDnsService: 'DNS service',
  wzDnsServiceHint: "The one that holds your domain's records now.",
  wzDnsCloudflare: 'Cloudflare, a «DNS only» record, no proxy',
  wzDnsDesec: 'deSEC, free dedyn.io domains',
  wzDnsToken: 'Token of the DNS service',
  wzDnsHintCloudflare: 'In the Cloudflare panel: My Profile → API Tokens → Create Token → template «Edit zone DNS»; under Zone Resources choose your domain. The token is stored encrypted.',
  wzDnsHintDesec: 'Sign in at desec.io, open Token Management and create a token. The token is stored encrypted.',
  wzVpsNote: "A VPS is a rented server with a public address, from a few euros a month. This computer connects to it over WireGuard by itself, and the VPS forwards viewers, chat and video here. The VPS provider sees viewers' addresses, like any internet provider, but not the content: only this computer decrypts HTTPS and video.",
  wzVpsAddress: 'VPS address',
  wzVpsAddressHint: "The server's public IPv4 address from the VPS provider's panel, for example 203.0.113.5. The domain's A record must point to it.",
  wzCfSees: 'What Cloudflare sees',
  wzCfSees1: "Cloudflare decrypts all of the site's traffic on its servers. It sees your viewers' IP addresses, the pages they open and the chat messages. So you give up part of your viewers' privacy. The site shows them a calm note about it.",
  wzCfSees2: 'This does not concern other SyrnykCast sites: your site and your browser reach them directly, not through Cloudflare.',
  wzCfSees3: 'If the provider gives a public address, even a changing one, do without Cloudflare: choose «With your own domain» and set up dynamic DNS. Viewers outside the home network do not get video through the tunnel yet: that needs a VPS or IPv6.',
  wzCfAccept: 'I understand what Cloudflare sees and turn the tunnel on',
  wzTunnelToken: 'Tunnel token',
  wzTunnelTokenHint: 'In the Cloudflare panel: Networking → Tunnels → Create a tunnel. Paste the whole install command Cloudflare shows: the wizard takes the token from it. The token is stored encrypted.',
  wzServiceUrl: 'In the Published application route, set Service URL to {url}',
  wzExternal: 'Find out my public address through ipify.org and icanhazip.com',
  wzAdvanced: 'More: moving and ports',
  wzPortsNote: 'The wizard has already chosen free ports. Change them only if the check asks for it.',
  wzPrevious: 'Old domain',
  wzPreviousHint: 'Fill in only when moving. Visitors are redirected to the new one.',
  wzHttpsPort: 'HTTPS port',
  wzHttpsPortHint: 'Keep 443 unless the provider blocks it.',
  wzAppPort: "Server's internal port",
  wzAppPortHint: 'It is reachable only on this computer.',
  wzMediaPort: 'UDP port for video',
  wzCheck: 'Check',
  wzChecking: 'Checking…',
  wzResult: '2. Check results',
  wzApplyHeading: '3. Applying',
  wzApplyNote: 'The settings are saved in your folder. For Caddy and the firewall the system asks for the administrator password.',
  wzSave: 'Save and apply',
  wzLaunchHeading: '4. Start',
  wzLaunch: 'Start the server',
  wzStop: 'Stop',
  wzCallFailed: 'The wizard could not do this. Run it again.',
  wzRunCommand: 'If no confirmation window appeared, run this in a terminal:',
  wzVpsScript: 'Script for the VPS',
  wzCopyScript: 'Copy the script',
  wzCopied: 'Copied',
  wzVpsTunnel: 'Tunnel to the VPS',
  wzVpsStep1: "1. Connect to the VPS (the ssh command from the VPS provider's e-mail or panel), sign in as root, paste this script into the terminal and press Enter. It holds the VPS's secret key: do not send it to anyone.",
  wzVpsStep2: '2. On this computer, run one command in a terminal. It installs the tunnel and a service for it, so the tunnel comes up by itself after every restart:',
  wzVpsStep3: "3. In the VPS provider's panel, open UDP 51820, TCP 80, TCP {https}, UDP {media} and TCP {media} if it has its own firewall. Then press «Check» at the top: the line saying the tunnel to the VPS is up means everything is connected. The files are in {folder}.",
  wzSaved: 'Settings saved.',
  wzWaitingAdmin: "Waiting for the administrator's confirmation…",
  wzStepDone: 'done',
  wzStepError: 'error',
  wzNotAllApplied: 'Not everything could be applied.',
  wzStarting: 'Starting…',
  wzStarted: 'The server is running.',
  wzCreateOwner: "Create the owner's account",
  wzOpenSite: 'Open the site',
  wzCodeNote: 'The link fills in the first-setup code itself. You need it only if you open the page some other way:',
  wzOutsideCheck: 'Check from outside: open {site}/check on a phone over mobile internet.',
  wzNext: "Sign-in through services and encoding are set up next in the site's admin panel. Do not close this terminal while you are streaming.",
  wzNoToken: 'Open the whole link that the syrnykcast setup command showed.',
  wzStopped: 'The server is stopped.',
  wzTokenSaved: 'Saved. Leave empty to keep it.',
  wzPortBusy: 'in use now',

  // ── Watch streaks: ordinal words ──
  // Ordinal words by number, separated by commas, starting from 0 (so the third word is for 2). English leaves it empty and writes 2nd, 3rd…; a language with its own words lists them here.
  streakOrdinals: '',

  // ── The page shown while the streamer's server is off (offline.html) ──
  offlinePageTitle: '{name} is offline now',
  offlineServerOff: 'The server is switched off now',
  offlineExplain: 'The streamer runs this site during streams. The page opens by itself when the server is back online.',
  offlineRetry: 'Try now',
  offlineNext: 'Next stream',
  offlineWhere: 'Where to talk',
};
