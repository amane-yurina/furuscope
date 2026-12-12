(async () => {
  async function waitFor(check, message) {
    const deadline = Date.now() + 30_000;
    do {
      const result = check();
      if (result) return result;
      await new Promise(resolve => setTimeout(resolve, 100));
    } while (Date.now() < deadline);
    throw new Error(document.querySelector('.error')?.textContent || message);
  }
  let failure = null;
  try {
    await window.__TAURI__.event.emit('native-smoke-stage', 'Waiting for fixture deck');
    const deck = await waitFor(() => document.querySelector('.deckhead .link'), 'Fixture deck did not render');
    const title = document.querySelector('.titlebar .title-drag');
    const icon = title?.firstElementChild;
    if (icon?.getAttribute('src') !== 'sakura-transparent.svg' || icon.nextSibling?.textContent.trim() !== 'Furuscope') {
      throw new Error('The title bar icon should precede the Furuscope name');
    }
    await waitFor(() => icon.naturalWidth > 0, 'The title bar icon did not load');
    if (document.querySelector('.titlebar a')) throw new Error('Unexpected title bar link');
    document.querySelector('.titlebar > button').click();
    const links = await waitFor(() => document.querySelector('.dialog .option-links'), 'Options links missing');
    if (/Commons image folder|Use automatic download/.test(links.closest('.dialog').textContent)) throw new Error('Unexpected image options');
    const [website, discord] = links.querySelectorAll('a');
    const privacy = links.closest('.dialog').querySelector('.sharing-option label + a');
    if (privacy?.href !== 'https://furuscope.com/policies/privacy' || privacy.textContent !== '(Privacy statement)') {
      throw new Error('Missing privacy link beside the replay sharing checkbox');
    }
    if (website?.href !== 'https://furuscope.com/' || website.textContent !== 'furuscope.com' ||
        discord?.href !== 'https://discord.gg/sTQfu8MAjR' || discord.textContent !== 'Join our Discord and report bug') {
      throw new Error('Incorrect website or bug report link in Options');
    }
    links.nextElementSibling.querySelector('button').click();
    await waitFor(() => !document.querySelector('.dialog'), 'Options did not close');
    deck.click();
    await window.__TAURI__.event.emit('native-smoke-stage', 'Opening deck export');
    const copy = await waitFor(() => document.querySelector('.dialog.actions button'), 'Export dialog did not open');
    copy.click();
    await window.__TAURI__.event.emit('native-smoke-stage', 'Waiting for clipboard export');
    await waitFor(() => !document.querySelector('.dialog.actions'), 'Clipboard export did not finish');
  } catch (error) {
    failure = String(error);
  }
  await window.__TAURI__.event.emit('native-smoke-finished', failure);
})();
