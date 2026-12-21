/**
 * Writes the README screenshots to images/ from the current UI and sample data
 * (scripts/readme-demo-backend.js). Starts its own dev server; needs Chrome or CHROME_PATH.
 *
 *   npm run screenshots:readme
 */
import { mkdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import puppeteer from 'puppeteer-core';
import { createServer } from 'vite';

const chromePath = process.env.CHROME_PATH || 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
const root = path.resolve(import.meta.dirname, '..');
const outDir = path.join(root, 'images');
const demoBackend = await readFile(path.join(root, 'scripts', 'readme-demo-backend.js'), 'utf8');
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Each shot starts from a fresh page, so no state carries over from the one before it. */
const SHOTS = [
  { files: ['screenshot2.png', 'screenshot1.png'], page: 'care', theme: 'dark', run: careShots },
  { files: ['screenshot3.png'], page: 'deepCleaner', run: deepCleanup },
  { files: ['screenshot4.png'], page: 'uninstaller', run: uninstallLeftovers },
  { files: ['screenshot5.png'], page: 'memoryCleaner' },
  { files: ['screenshot6.png'], page: 'monitor', theme: 'dark' },
  { files: ['screenshot7.png'], page: 'inputLock' },
  { files: ['screenshot8.png'], page: 'mouseJiggler' },
  { files: ['screenshot9.png'], page: 'cleaner', run: search },
  { files: ['screenshot10.png'], page: 'cleaner' },
  { files: ['screenshot11.png'], page: 'care', run: startupManager },
  { files: ['screenshot12.png'], page: 'power', theme: 'dark', run: shutdownTimer },
  { files: ['screenshot13.png'], page: 'information' },
  { files: ['screenshot14.png'], page: 'history' },
];

/** Runs in the page: the store that owns theme and navigation. */
const appAction = (page, action, value) =>
  page.evaluate(
    (name, argument) =>
      document.querySelector('#app').__vue_app__.config.globalProperties.$pinia._s.get('app')[name](argument),
    action,
    value
  );

async function careShots(page, shot) {
  await page.click('button.scan');
  await pause(1500);
  await shot('screenshot2.png');
  await appAction(page, 'setTheme', 'light');
  await page.evaluate(() => window.__demo.finishCareScan());
  await page.waitForSelector('.sections');
  await pause(600);
  await shot('screenshot1.png');
}

async function deepCleanup(page, shot) {
  await page.click('.pt-page-actions .pt-btn-primary');
  await page.waitForSelector('.groups');
  await pause(700);
  await shot('screenshot3.png');
}

async function uninstallLeftovers(page, shot) {
  await page.waitForSelector('button[aria-label="Uninstall Photo Studio"]');
  await page.click('button[aria-label="Uninstall Photo Studio"]');
  await page.waitForSelector('.pt-modal-foot .pt-btn-danger');
  await page.click('.pt-modal-foot .pt-btn-danger');
  await page.waitForSelector('.pt-action-bar');
  await pause(700);
  await shot('screenshot4.png');
}

async function search(page, shot) {
  await page.keyboard.down('Control');
  await page.keyboard.press('KeyK');
  await page.keyboard.up('Control');
  await pause(200);
  await page.keyboard.type('mem');
  await pause(500);
  await shot('screenshot9.png');
}

async function startupManager(page, shot) {
  await page.click('.pt-segment [role="tab"]:nth-child(2)');
  await pause(900);
  await shot('screenshot11.png');
}

async function shutdownTimer(page, shot) {
  await page.click('.timer .pt-btn-primary');
  await page.waitForSelector('.pt-dialog-footer .pt-btn-danger');
  await page.click('.pt-dialog-footer .pt-btn-danger');
  await page.waitForSelector('.countdown');
  await pause(500);
  await shot('screenshot12.png');
}

async function capture(browser, url, { files, page: pageId, theme = 'light', run }) {
  const context = await browser.createBrowserContext();
  const page = await context.newPage();
  page.setDefaultTimeout(10_000);
  const problems = [];
  page.on('pageerror', (error) => problems.push(String(error)));
  await page.evaluateOnNewDocument(demoBackend);
  await page.goto(url, { waitUntil: 'load', timeout: 60_000 });
  await page.waitForSelector('.nav-item', { timeout: 30_000 });
  await appAction(page, 'setTheme', theme);
  await appAction(page, 'navigate', pageId);
  await pause(1200);

  const shot = async (file) => {
    // Off every control, so no button is caught in its hover state.
    await page.mouse.move(640, 799);
    await pause(250);
    await page.screenshot({ path: path.join(outDir, file) });
    console.log(`wrote images/${file}`);
  };
  if (run) await run(page, shot);
  else await shot(files[0]);

  const missing = await page.evaluate(() => [...window.__demo.missing]);
  if (missing.length) problems.push(`no sample data for: ${missing.join(', ')}`);
  await context.close();
  if (problems.length) throw new Error(`${pageId}: ${problems.join('; ')}`);
}

await mkdir(outDir, { recursive: true });
const server = await createServer({ root, logLevel: 'error', server: { host: '127.0.0.1', port: 5199, strictPort: false } });
let browser;
try {
  await server.listen();
  const url = server.resolvedUrls.local[0];
  browser = await puppeteer.launch({
    executablePath: chromePath,
    headless: true,
    defaultViewport: { width: 1280, height: 800, deviceScaleFactor: 2 },
    args: ['--hide-scrollbars'],
  });
  // The first page also warms the dev server; the rest are independent of each other.
  await capture(browser, url, SHOTS[0]);
  for (let i = 1; i < SHOTS.length; i += 4) {
    await Promise.all(SHOTS.slice(i, i + 4).map((shot) => capture(browser, url, shot)));
  }
} finally {
  await browser?.close();
  await server.close();
}
