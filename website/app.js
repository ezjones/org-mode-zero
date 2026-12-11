(() => {
  'use strict';

  const RELEASE_CONFIG = {
    repo: 'ezjones/org-mode-zero',
    version: '0.1.0',
    autoCheckLatest: true,
  };

  const HERO_THEMES = {
    light: {
      src: 'screenshots/editor-light.png',
      alt: 'Real screenshot of Org Mode Zero editing projects.org in Doom One Light with sidebar TODO filters, priorities, tags, and checklists',
      caption: 'Real capture · <code>projects.org</code> in Doom One Light',
    },
    dark: {
      src: 'screenshots/editor-dark.png',
      alt: 'Real screenshot of Org Mode Zero editing projects.org in Doom Tokyo Night with sidebar TODO filters, priorities, tags, and checklists',
      caption: 'Real capture · <code>projects.org</code> in Doom Tokyo Night',
    },
  };

  const GALLERY_PLATES = {
    agenda: {
      title: 'Week Visual Agenda',
      desc: 'Seven-day schedule with overdue summary, today highlight, deadlines, and one-key switching between Day, Week, Month, TODOs, and Match views.',
      hasDark: true,
      light: 'screenshots/agenda-week-light.png',
      dark: 'screenshots/agenda-week-dark.png',
      altLight: 'Real screenshot of Org Mode Zero Week visual agenda in Doom One Light',
      altDark: 'Real screenshot of Org Mode Zero Week visual agenda in Doom Tokyo Night',
    },
    editor: {
      title: 'Outline Editor & Sidebar Filters',
      desc: 'Unfolded projects.org buffer with TODO states, priorities, tags, property drawers, checklists, and live workspace TODO counters in the sidebar.',
      hasDark: true,
      light: 'screenshots/editor-light.png',
      dark: 'screenshots/editor-dark.png',
      altLight: 'Real screenshot of Org Mode Zero outline editor in Doom One Light',
      altDark: 'Real screenshot of Org Mode Zero outline editor in Doom Tokyo Night',
    },
    reader: {
      title: 'Live Reader & Typst Export',
      desc: 'Typeset preview of Field Notes on Slow Work rendered natively with embedded Typst. Switch templates or export straight to PDF, Word, EPUB, HTML, and Markdown.',
      hasDark: false,
      light: 'screenshots/reader-export.png',
      altLight: 'Real screenshot of Org Mode Zero live Typst Reader and PDF export preview',
    },
    search: {
      title: 'Instant Fuzzy Search',
      desc: 'Full-text, heading, file, and tab search powered by nucleo-matcher with a live rendered preview pane beside every match.',
      hasDark: false,
      light: 'screenshots/search-light.png',
      altLight: 'Real screenshot of Org Mode Zero instant fuzzy search with live preview pane',
    },
  };

  /* ------------------------------------------------------------------------
     1. Release Links & OS Detection
     ------------------------------------------------------------------------ */
  function buildReleaseUrls(version) {
    const tag = `v${version}`;
    const base = `https://github.com/${RELEASE_CONFIG.repo}/releases/download/${tag}`;
    const winFile = `orgzero-${version}-windows-x64.zip`;
    const macFile = `orgzero-${version}-macos-arm64.tar.gz`;
    const linuxFile = `orgzero-${version}-linux-x64.tar.gz`;
    return {
      tag,
      winFile,
      macFile,
      linuxFile,
      winUrl: `${base}/${winFile}`,
      macUrl: `${base}/${macFile}`,
      hasMac: false,
      linuxUrl: `${base}/${linuxFile}`,
      sumsUrl: `${base}/SHA256SUMS`,
    };
  }

  function detectOS() {
    const ua = (navigator.userAgentData?.platform || navigator.platform || navigator.userAgent || '').toLowerCase();
    if (ua.includes('win')) return 'windows';
    if (ua.includes('mac')) return 'macos';
    if (ua.includes('linux') || ua.includes('x11')) return 'linux';
    return 'windows';
  }

  function applyReleaseMetadata(urls) {
    document.querySelectorAll('[data-release-tag]').forEach((el) => {
      el.textContent = urls.tag;
    });
    document.querySelectorAll('[data-dl-windows]').forEach((el) => el.setAttribute('href', urls.winUrl));
    document.querySelectorAll('[data-dl-windows-name]').forEach((el) => { el.textContent = urls.winFile; });
    // No macOS build is made yet: its button shows only when a release carries one.
    document.querySelectorAll('[data-dl-macos]').forEach((el) => {
      el.hidden = !urls.hasMac;
      if (urls.hasMac) el.setAttribute('href', urls.macUrl);
    });
    if (urls.hasMac) {
      document.querySelectorAll('[data-dl-macos-name]').forEach((el) => { el.textContent = urls.macFile; });
      document.querySelectorAll('[data-mac-missing]').forEach((el) => { el.hidden = true; });
    }
    document.querySelectorAll('[data-dl-linux]').forEach((el) => el.setAttribute('href', urls.linuxUrl));
    document.querySelectorAll('[data-dl-linux-name]').forEach((el) => { el.textContent = urls.linuxFile; });
    document.querySelectorAll('[data-dl-sums]').forEach((el) => el.setAttribute('href', urls.sumsUrl));

    const os = detectOS();
    const heroBtn = document.getElementById('hero-primary-cta');
    const heroLabel = document.getElementById('hero-cta-label');
    const launchCmd = document.getElementById('cmd-launch');

    if (heroBtn && heroLabel) {
      if (os === 'linux') {
        heroBtn.setAttribute('href', urls.linuxUrl);
        heroLabel.textContent = 'Download for Linux · Free';
      } else if (os === 'macos' && urls.hasMac) {
        heroBtn.setAttribute('href', urls.macUrl);
        heroLabel.textContent = 'Download for macOS · Free';
      } else if (os === 'macos') {
        heroBtn.setAttribute('href', '#download');
        heroLabel.textContent = 'Downloads · Windows and Linux';
      } else {
        heroBtn.setAttribute('href', urls.winUrl);
        heroLabel.textContent = 'Download for Windows · Free';
      }
    }

    if (launchCmd && os === 'windows') {
      launchCmd.innerHTML = '<code>orgzero.exe --root C:\\Users\\you\\notes</code>';
    }

    document.querySelectorAll('.dl-col[data-platform]').forEach((col) => {
      const match = col.getAttribute('data-platform') === os;
      const badge = col.querySelector('.os-tag');
      if (badge) badge.hidden = !match;
    });
  }

  async function refreshLatestRelease() {
    if (!RELEASE_CONFIG.autoCheckLatest || !window.fetch) return;
    try {
      const res = await fetch(`https://api.github.com/repos/${RELEASE_CONFIG.repo}/releases`, {
        headers: { Accept: 'application/vnd.github+json' },
      });
      if (!res.ok) return;
      const releases = await res.json();
      if (!Array.isArray(releases) || releases.length === 0) return;
      const latest = releases[0];
      const cleanVer = String(latest.tag_name || '').replace(/^v/, '');
      if (!/^\d+\.\d+\.\d+$/.test(cleanVer)) return;

      const urls = buildReleaseUrls(cleanVer);
      if (Array.isArray(latest.assets)) {
        const winAsset = latest.assets.find((a) => a.name?.endsWith('windows-x64.zip'));
        const macAsset = latest.assets.find((a) => /macos|darwin/i.test(a.name || '') && /\.(dmg|zip|tar\.gz)$/i.test(a.name || ''));
        const linuxAsset = latest.assets.find((a) => a.name?.endsWith('linux-x64.tar.gz'));
        const sumsAsset = latest.assets.find((a) => a.name === 'SHA256SUMS');
        if (winAsset?.browser_download_url) { urls.winUrl = winAsset.browser_download_url; urls.winFile = winAsset.name; }
        if (macAsset?.browser_download_url) { urls.macUrl = macAsset.browser_download_url; urls.macFile = macAsset.name; urls.hasMac = true; }
        if (linuxAsset?.browser_download_url) { urls.linuxUrl = linuxAsset.browser_download_url; urls.linuxFile = linuxAsset.name; }
        if (sumsAsset?.browser_download_url) { urls.sumsUrl = sumsAsset.browser_download_url; }
      }
      applyReleaseMetadata(urls);
    } catch {
      // Offline or rate-limited: keep configured fallback links.
    }
  }

  /* ------------------------------------------------------------------------
     2. Hero Real-Screenshot Light / Dark Switch
     ------------------------------------------------------------------------ */
  function initHeroPlate() {
    const img = document.getElementById('hero-screenshot');
    const caption = document.getElementById('hero-plate-caption');
    if (!img || !caption) return;

    document.querySelectorAll('[data-hero-theme]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const mode = btn.getAttribute('data-hero-theme');
        const cfg = HERO_THEMES[mode];
        if (!cfg) return;

        img.src = cfg.src;
        img.alt = cfg.alt;
        caption.innerHTML = cfg.caption;

        document.querySelectorAll('[data-hero-theme]').forEach((b) => {
          const active = b === btn;
          b.classList.toggle('is-active', active);
          b.setAttribute('aria-pressed', String(active));
        });
      });
    });
  }

  /* ------------------------------------------------------------------------
     2b. Sidebar Refile: While Dragging / After the Drop
     ------------------------------------------------------------------------ */
  const REFILE_STEPS = {
    drag: {
      src: 'screenshots/sidebar-drag.png',
      alt: "Real screenshot: the heading 'Paint the panels' is dragged in the sidebar onto 'Website refresh'; the text still shows it under Garden shed",
      caption: 'Dragging <code>Paint the panels</code> onto <code>Website refresh</code>',
    },
    after: {
      src: 'screenshots/sidebar-after.png',
      alt: "Real screenshot after the drop: 'Paint the panels' is gone from Garden shed in the sidebar and in the text, and the status line reads Moved Paint the panels",
      caption: 'The text has moved with it; the status line reads <code>Moved Paint the panels</code>',
    },
  };

  const PANES_STEPS = {
    play: {
      src: 'screenshots/panes-drag.gif',
      alt: 'Short clip: the tab journal.org is picked up and dragged to the right; a shaded frame covers the right half of the pane, and on release journal.org opens in its own pane there',
      caption: 'Five seconds: pick up <code>journal.org</code>, drop it on the right',
    },
    a: {
      src: 'screenshots/panes-drag.png',
      alt: 'Real screenshot: the tab journal.org is dragged over the right half of the editor; a shaded blue frame covers that half and a small journal.org tag follows the pointer',
      caption: 'Dragging <code>journal.org</code>: the frame marks the right half',
    },
    b: {
      src: 'screenshots/panes-after.png',
      alt: 'Real screenshot after the drop: projects.org on the left and journal.org in a new pane on the right',
      caption: 'Dropped: <code>journal.org</code> has its own pane on the right',
    },
  };

  const NARROW_STEPS = {
    a: {
      src: 'screenshots/narrow-hover.png',
      alt: 'Real screenshot: the pointer is over the dot beside the heading Garden shed and a tooltip reads Narrow',
      caption: 'Hover a heading: the dot says <code>Narrow</code>',
    },
    b: {
      src: 'screenshots/narrow-widen.png',
      alt: 'Real screenshot of the narrowed view: only Garden shed and its subtree, the dot filled with a halo and a tooltip that reads Widen',
      caption: 'Narrowed to <code>Garden shed</code>: the filled dot says <code>Widen</code>',
    },
  };

  const FOLD_STEPS = {
    a: {
      src: 'screenshots/fold-overview.png',
      alt: 'Real screenshot: projects.org folded to its four top headings, each ending in an ellipsis',
      caption: 'After <kbd>Shift+Tab</kbd>: the file as its top headings',
    },
    b: {
      src: 'screenshots/fold-open.png',
      alt: 'Real screenshot: the heading Website refresh opened with Tab, showing its three tasks, while the other top headings stay folded',
      caption: '<kbd>Tab</kbd> on <code>Website refresh</code> opens it; the rest stay folded',
    },
  };

  // A plate with a two-step switch: the buttons carry `attr`, the image and caption have ids.
  function bindSteps(attr, imgId, captionId, steps) {
    const img = document.getElementById(imgId);
    const caption = document.getElementById(captionId);
    if (!img || !caption) return;

    const buttons = document.querySelectorAll('[' + attr + ']');
    buttons.forEach((btn) => {
      btn.addEventListener('click', () => {
        const cfg = steps[btn.getAttribute(attr)];
        if (!cfg) return;
        img.src = cfg.src;
        img.alt = cfg.alt;
        caption.innerHTML = cfg.caption;
        buttons.forEach((b) => {
          const active = b === btn;
          b.classList.toggle('is-active', active);
          b.setAttribute('aria-pressed', String(active));
        });
      });
    });
  }

  function initRefilePlate() {
    bindSteps('data-refile-step', 'refile-screenshot', 'refile-caption', REFILE_STEPS);
    bindSteps('data-panes-step', 'panes-screenshot', 'panes-caption', PANES_STEPS);
    bindSteps('data-narrow-step', 'narrow-screenshot', 'narrow-caption', NARROW_STEPS);
    bindSteps('data-fold-step', 'fold-screenshot', 'fold-caption', FOLD_STEPS);
  }

  /* ------------------------------------------------------------------------
     3. Curated Real-App Plate Gallery
     ------------------------------------------------------------------------ */
  function initGallery() {
    const img = document.getElementById('gallery-img');
    const title = document.getElementById('gallery-title');
    const desc = document.getElementById('gallery-desc');
    const themeToggle = document.getElementById('gallery-theme-toggle');
    if (!img || !title || !desc) return;

    let currentPlate = 'agenda';
    let currentTheme = 'light';

    function render() {
      const plate = GALLERY_PLATES[currentPlate];
      if (!plate) return;

      const useDark = plate.hasDark && currentTheme === 'dark';
      img.src = useDark ? plate.dark : plate.light;
      img.alt = useDark ? plate.altDark : plate.altLight;
      title.textContent = plate.title;
      desc.textContent = plate.desc;

      if (themeToggle) {
        themeToggle.hidden = !plate.hasDark;
      }

      document.querySelectorAll('.tab-btn[data-plate]').forEach((tab) => {
        const active = tab.getAttribute('data-plate') === currentPlate;
        tab.classList.toggle('is-active', active);
        tab.setAttribute('aria-selected', String(active));
      });

      document.querySelectorAll('.contact-thumb[data-plate]').forEach((thumb) => {
        const key = thumb.getAttribute('data-plate');
        const active = key === currentPlate;
        thumb.classList.toggle('is-active', active);
        if (active && plate.hasDark) {
          const thumbImg = thumb.querySelector('img');
          const thumbLabel = thumb.querySelector('span');
          if (thumbImg) thumbImg.src = useDark ? plate.dark : plate.light;
          if (thumbLabel) {
            const baseName = key === 'editor' ? 'Outline Editor' : 'Visual Agenda';
            thumbLabel.textContent = `${baseName} · ${useDark ? 'Dark' : 'Light'}`;
          }
          thumb.setAttribute('data-plate-theme', useDark ? 'dark' : 'light');
        }
      });

      document.querySelectorAll('[data-gallery-theme]').forEach((btn) => {
        const active = btn.getAttribute('data-gallery-theme') === currentTheme;
        btn.classList.toggle('is-active', active);
        btn.setAttribute('aria-pressed', String(active));
      });
    }

    document.querySelectorAll('[data-plate]').forEach((el) => {
      el.addEventListener('click', () => {
        currentPlate = el.getAttribute('data-plate') || 'agenda';
        const preferredTheme = el.getAttribute('data-plate-theme');
        if (preferredTheme === 'light' || preferredTheme === 'dark') {
          currentTheme = preferredTheme;
        }
        render();
      });
    });

    document.querySelectorAll('[data-gallery-theme]').forEach((btn) => {
      btn.addEventListener('click', () => {
        currentTheme = btn.getAttribute('data-gallery-theme') || 'light';
        render();
      });
    });

    render();
  }

  /* ------------------------------------------------------------------------
     4. Keybinding Preset Column Filter
     ------------------------------------------------------------------------ */
  function initPresetTable() {
    const table = document.getElementById('keys-table');
    if (!table) return;

    document.querySelectorAll('[data-preset-col]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const col = btn.getAttribute('data-preset-col') || 'all';
        table.setAttribute('data-highlight', col);
        document.querySelectorAll('[data-preset-col]').forEach((b) => {
          const active = b === btn;
          b.classList.toggle('is-active', active);
          b.setAttribute('aria-pressed', String(active));
        });
      });
    });
  }

  /* ------------------------------------------------------------------------
     5. Lightbox for Full-Resolution Screenshot Inspection
     ------------------------------------------------------------------------ */
  function initLightbox() {
    const dialog = document.getElementById('lightbox');
    const lbImg = document.getElementById('lightbox-img');
    const lbCap = document.getElementById('lightbox-caption');
    const lbClose = document.getElementById('lightbox-close');
    const zoomBtn = document.getElementById('gallery-zoom-btn');
    if (!dialog || !lbImg || !lbCap) return;

    function openLightbox(src, alt) {
      lbImg.src = src;
      lbImg.alt = alt;
      lbCap.textContent = alt;
      dialog.showModal();
    }

    document.querySelectorAll('img[data-zoomable]').forEach((img) => {
      img.addEventListener('click', () => openLightbox(img.src, img.alt));
    });

    if (zoomBtn) {
      zoomBtn.addEventListener('click', () => {
        const gImg = document.getElementById('gallery-img');
        if (gImg) openLightbox(gImg.src, gImg.alt);
      });
    }

    if (lbClose) {
      lbClose.addEventListener('click', () => dialog.close());
    }

    dialog.addEventListener('click', (e) => {
      if (e.target === dialog) dialog.close();
    });
  }

  /* ------------------------------------------------------------------------
     6. Copy-to-Clipboard Controls
     ------------------------------------------------------------------------ */
  function initCopyButtons() {
    document.querySelectorAll('.copy-btn[data-copy]').forEach((btn) => {
      btn.addEventListener('click', async () => {
        const target = document.getElementById(btn.getAttribute('data-copy'));
        const text = target?.textContent?.trim();
        if (!text) return;

        try {
          await navigator.clipboard.writeText(text);
          const original = btn.textContent;
          btn.textContent = 'Copied';
          btn.classList.add('is-copied');
          setTimeout(() => {
            btn.textContent = original;
            btn.classList.remove('is-copied');
          }, 1800);
        } catch {
          const range = document.createRange();
          range.selectNodeContents(target);
          const sel = window.getSelection();
          sel?.removeAllRanges();
          sel?.addRange(range);
        }
      });
    });
  }

  applyReleaseMetadata(buildReleaseUrls(RELEASE_CONFIG.version));
  initHeroPlate();
  initRefilePlate();
  initGallery();
  initPresetTable();
  initLightbox();
  initCopyButtons();
  refreshLatestRelease();
})();
