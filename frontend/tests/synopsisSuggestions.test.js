import test from 'node:test';
import assert from 'node:assert/strict';

test('suggests distinct atmospheres only when the synopsis supports them', async () => {
  const { suggestFromSynopsis } = await import('../src/lib/synopsisSuggestions.js');
  const dark = suggestFromSynopsis('Una maldición acecha entre las ruinas. Los vampiros gobiernan bajo una noche eterna.');
  const warm = suggestFromSynopsis('Una amistad crece en un refugio acogedor, entre risas y momentos de ternura.');
  assert.ok(dark.vibes.includes('dark'));
  assert.ok(warm.vibes.includes('cozy'));
  assert.ok(dark.atmosphere.darkness > warm.atmosphere.darkness);
  assert.deepEqual(suggestFromSynopsis('').vibes, []);
  assert.deepEqual(suggestFromSynopsis('Una mujer llega a Madrid.').vibes, []);
});
