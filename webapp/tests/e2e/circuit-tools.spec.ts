import { expect, test } from '@playwright/test';

test('calculates the loaded divider, downloads source and restores the prior workspace', async ({ page }) => {
  await page.goto('/');
  await page.evaluate(() => localStorage.setItem('kessetsu.workspace.draft.v1', JSON.stringify({
    schema_version: 'kessetsu.web-draft.v1', saved_at: new Date().toISOString(),
    name: 'My prior circuit', source: 'net GND\nnet OUT\nsource V1 5V\nresistor R1 1000\nconnect V1.plus, R1.p1 to OUT\nconnect V1.minus, R1.p2 to GND\nsimulate op\n', dirty: true,
  })));
  await page.getByRole('navigation', { name: 'Footer navigation' }).getByRole('link', { name: 'Calculators', exact: true }).click();
  await expect(page.getByRole('link', { name: /Loaded voltage divider/ })).toBeVisible();
  await expect(page.getByRole('link', { name: /RC low-pass filter/ })).toBeVisible();
  await expect(page.getByRole('link', { name: /Non-inverting op-amp/ })).toBeVisible();
  await expect(page.getByRole('link', { name: /Zener shunt regulator/ })).toBeVisible();
  await page.getByRole('link', { name: /Loaded voltage divider/ }).click();
  await expect(page.getByRole('link', { name: '← All calculators' })).toHaveAttribute('href', '/tools/');
  await expect(page.getByRole('navigation', { name: 'Calculators footer navigation' })).toBeVisible();
  await page.getByLabel('Component values', { exact: true }).selectOption('exact');
  await page.getByRole('button', { name: 'Calculate circuit' }).click();
  const output = page.getByRole('region', { name: 'Calculation results' });
  await expect(output.locator('dl > div').filter({ has: page.locator('dt', { hasText: /^Loaded output$/ }) })).toContainText('3 V');
  await expect(output).toContainText('15 kΩ');
  await page.screenshot({ path: 'test-results/circuit-tool-desktop.png', fullPage: true });
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download .kess' }).click();
  expect((await download).suggestedFilename()).toBe('voltage-divider.kess');
  await page.getByRole('button', { name: 'Open in editor' }).click();
  await expect(page.getByTestId('compile-status')).toContainText('Source valid');
  await expect(page.locator('.document-title')).toContainText('Loaded voltage divider');
  await page.getByRole('button', { name: 'Focus simulation view' }).click();
  await expect(page.getByTestId('simulation-summary')).toHaveAttribute('data-state', 'succeeded', { timeout: 20_000 });
  await expect(page.locator('.op-grid > div').filter({ hasText: 'V(out)' })).toContainText('3.000 V');
  await expect(page.locator('.run-status')).toContainText('Simulation complete');
  await page.getByRole('button', { name: 'Export', exact: true }).click();
  const svgDownload = page.waitForEvent('download');
  await page.locator('[data-export-format="svg"]').click();
  expect((await svgDownload).suggestedFilename()).toBe('loaded-voltage-divider.svg');
  await page.getByRole('button', { name: 'Close export' }).click();
  await page.getByRole('button', { name: 'File', exact: true }).click();
  page.once('dialog', (dialog) => dialog.accept());
  await page.getByRole('menuitem', { name: 'Restore previous circuit' }).click();
  await expect(page.locator('.document-title')).toContainText('My prior circuit');
  await expect(page.getByTestId('compile-status')).toContainText('Source valid');
});

test('RC rounding changes achieved cutoff, rejects wrong units and stays usable on mobile', async ({ page, browser, baseURL }) => {
  await page.goto('/tools/rc-lowpass/');
  await expect(page.getByRole('link', { name: '← All calculators' })).toHaveAttribute('href', '/tools/');
  await page.getByLabel('Component values', { exact: true }).selectOption('e12');
  await page.getByRole('button', { name: 'Calculate circuit' }).focus();
  await page.keyboard.press('Enter');
  const output = page.getByRole('region', { name: 'Calculation results' });
  await expect(output).toContainText('150 nF');
  await expect(output).toContainText('1.06103 kHz');
  await page.getByLabel('Target cutoff frequency', { exact: true }).fill('1V');
  await expect(page.getByText('Values changed — click Calculate circuit to update.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Open in editor' })).toBeDisabled();
  await page.getByRole('button', { name: 'Calculate circuit' }).click();
  await expect(page.getByRole('alert')).toContainText('unit mismatch');
  await expect(page.getByRole('button', { name: 'Open in editor' })).toHaveCount(0);
  await page.getByLabel('Target cutoff frequency', { exact: true }).fill('2kHz');
  await page.getByRole('button', { name: 'Calculate circuit' }).click();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.screenshot({ path: 'test-results/circuit-tool-mobile.png', fullPage: true });
  const noJs = await browser.newContext({ javaScriptEnabled: false, baseURL });
  try {
    const staticPage = await noJs.newPage();
    await staticPage.goto('/tools/rc-lowpass/');
    await expect(staticPage.getByRole('heading', { name: 'RC low-pass filter', exact: true })).toBeVisible();
    await expect(staticPage.getByText('C = 1 / (2π × R × cutoff frequency)', { exact: true })).toBeVisible();
  } finally { await noJs.close(); }
  await page.getByRole('button', { name: 'Open in editor' }).click();
  await expect(page.getByTestId('compile-status')).toContainText('Source valid');
  await page.getByRole('button', { name: 'Focus simulation view' }).click();
  await expect(page.getByTestId('simulation-summary')).toHaveAttribute('data-state', 'succeeded', { timeout: 20_000 });
  await expect(page.getByLabel('Signal', { exact: true })).toHaveValue('out');
  await expect(page.locator('.result-plot')).toHaveCount(2);
});

test('calculates non-inverting op-amp and Zener shunt regulator and opens valid circuits in editor', async ({ page }) => {
  await page.goto('/tools/');
  await expect(page.getByRole('link', { name: /Loaded voltage divider/ })).toHaveAttribute('href', '/tools/voltage-divider/');
  await expect(page.getByRole('link', { name: /RC low-pass filter/ })).toHaveAttribute('href', '/tools/rc-lowpass/');
  await expect(page.getByRole('link', { name: /Non-inverting op-amp/ })).toHaveAttribute('href', '/tools/non-inverting-opamp/');
  await expect(page.getByRole('link', { name: /Zener shunt regulator/ })).toHaveAttribute('href', '/tools/zener-regulator/');

  await page.getByRole('link', { name: /Non-inverting op-amp/ }).click();
  await expect(page.getByRole('heading', { name: 'Non-inverting op-amp', exact: true })).toBeVisible();
  await page.getByLabel('Component values', { exact: true }).selectOption('e24');
  await page.getByRole('button', { name: 'Calculate circuit' }).click();
  const opampOutput = page.getByRole('region', { name: 'Calculation results' });
  await expect(opampOutput).toContainText('91 kΩ');
  await expect(opampOutput).toContainText('10.1 V/V');
  await page.getByRole('button', { name: 'Open in editor' }).click();
  await expect(page.getByTestId('compile-status')).toContainText('Source valid');

  await page.goto('/tools/zener-regulator/');
  await expect(page.getByRole('heading', { name: 'Zener shunt regulator', exact: true })).toBeVisible();
  await page.getByLabel('Component values', { exact: true }).selectOption('exact');
  await page.getByRole('button', { name: 'Calculate circuit' }).click();
  const zenerOutput = page.getByRole('region', { name: 'Calculation results' });
  await expect(zenerOutput).toContainText('460 Ω');
  await expect(zenerOutput).toContainText('510 Ω');
  await expect(zenerOutput).toContainText('5.1 V');
  await page.getByRole('button', { name: 'Open in editor' }).click();
  await expect(page.getByTestId('compile-status')).toContainText('Source valid');
});
