(async () => {
  async function waitFor(check, message) {
    const deadline = Date.now() + 30_000;
    do {
      const result = await check();
      if (result) return result;
      await new Promise(resolve => setTimeout(resolve, 100));
    } while (Date.now() < deadline);
    throw new Error(document.querySelector('.error')?.textContent || message);
  }
  function checkExportFooter() {
    const footer = document.querySelector('.sheet footer');
    const credit = footer?.querySelector('small');
    if (footer?.querySelector('b')?.textContent !== 'furuscope.com' ||
        !credit?.textContent.includes('BakaFire,TOKIAME') ||
        footer.textContent !== 'furuscope.com' + credit.textContent) {
      throw new Error('Export footer should contain only the site and artwork credit');
    }
  }
  let failure = null;
  try {
    await window.__TAURI__.event.emit('native-smoke-stage', 'Waiting for fixture deck');
    const deck = await waitFor(() => document.querySelector('.deckhead .link'), 'Fixture deck did not render');
    const skip = await waitFor(() => document.querySelector('.dialog .actions button'), 'Sharing prompt missing');
    const config = () => window.__TAURI__.core.invoke('config');
    const before = await waitFor(async () => {
      const snapshot = await config();
      return snapshot.settings.LastSharingPromptVersion && snapshot;
    }, 'Prompt version was not saved');
    if (before.showSharingPrompt || before.settings.ShareReplays !== false) {
      throw new Error('Showing the prompt should record the version and preserve refusal');
    }
    skip.click();
    await waitFor(() => !document.querySelector('.modal'), 'Sharing prompt did not close');
    if ((await config()).settings.ShareReplays !== false) throw new Error('Skipping should keep sharing off');
    const title = document.querySelector('.titlebar .title-drag');
    const icon = title?.firstElementChild;
    if (icon?.getAttribute('src') !== 'sakura-transparent.svg' || icon.nextSibling?.textContent.trim() !== 'Furuscope') {
      throw new Error('The title bar icon should precede the Furuscope name');
    }
    await waitFor(() => icon.naturalWidth > 0, 'The title bar icon did not load');
    if (document.querySelector('.titlebar a')) throw new Error('Unexpected title bar link');
    document.querySelector('.titlebar > button').click();
    const links = await waitFor(() => document.querySelector('.dialog .option-links'), 'Options links missing');
    if(before.settings.Language==='ko'){
      const background=()=>document.querySelector('.deck-info .caption')?.style.backgroundImage;
      await waitFor(()=>background()?.includes('na_01_yurina_o_n_1.webp'),'Korean deck artwork missing');
      const strip=document.querySelector('.deck-info .strip');
      strip.dispatchEvent(new MouseEvent('mouseover',{bubbles:true}));
      await waitFor(()=>document.querySelector('.hovercard')?.naturalWidth>0,'WebP preview did not decode');
      strip.dispatchEvent(new MouseEvent('mouseout',{bubbles:true}));
      const language=links.closest('.dialog').querySelector('select');
      language.value='en';
      language.dispatchEvent(new Event('change',{bubbles:true}));
      await waitFor(()=>background()?.includes('na_01_yurina_o_n_1.png'),'Language switch did not restore Commons art');
    }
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
    if (document.querySelector('.history .link')) throw new Error('Unexpected per-match export button');
    document.querySelector('.deck-info .panel-heading button').click();
    await waitFor(() => document.querySelectorAll('.sheet .deckhead').length === 2, 'Both decks should be exported');
    checkExportFooter();
    document.querySelector('.dialog.actions button:last-child').click();
    await waitFor(() => !document.querySelector('.dialog'), 'Deck export did not close');
    for (const tab of document.querySelectorAll('.statistics .tabs button')) {
      tab.click();
      await waitFor(() => tab.getAttribute('aria-pressed') === 'true', 'Stats tab did not activate');
      const checks = [...document.querySelectorAll('.chart-filters input')];
      if (checks.length < 3 || checks.some((input,i) => input.checked !== (i < 3))) {
        throw new Error('Expected all three damage filters by default');
      }
      const result = document.querySelector('.graphs > .match-result');
      if (result?.textContent !== 'Victory') throw new Error('Missing result inside scrollable graph');
      document.querySelector('.statistics .panel-heading button').click();
      const sheet = await waitFor(() => document.querySelector('.sheet'), 'Stats export did not open');
      checkExportFooter();
      if (sheet.querySelector('h3')?.textContent !== tab.textContent ||
          sheet.querySelector('.match-result')?.textContent !== result.textContent ||
          sheet.querySelector('input,button,.graphs') ||
          sheet.querySelectorAll('.series').length !== document.querySelectorAll('.graphs .series').length) {
        throw new Error('Stats export should show the active tab and full chart without controls');
      }
      document.querySelector('.dialog.actions button:last-child').click();
      await waitFor(() => !document.querySelector('.dialog'), 'Stats export did not close');
    }
    deck.click();
    await window.__TAURI__.event.emit('native-smoke-stage', 'Opening deck export');
    const copy = await waitFor(() => document.querySelector('.dialog.actions button'), 'Export dialog did not open');
    checkExportFooter();
    copy.click();
    await window.__TAURI__.event.emit('native-smoke-stage', 'Waiting for clipboard export');
    await waitFor(() => !document.querySelector('.dialog.actions'), 'Clipboard export did not finish');
  } catch (error) {
    failure = String(error);
  }
  await window.__TAURI__.event.emit('native-smoke-finished', failure);
})();
