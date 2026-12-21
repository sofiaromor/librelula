const RULES = [
  ['dark', /\b(vampiros?|noche eterna|sombr[ií][oa]s?|maldici[oó]n|tinieblas)\b/iu, { darkness: 24 }],
  ['unsettling', /\b(acecha[nr]?|pesadillas?|terror|inquietante)\b/iu, { tension: 20, darkness: 8 }],
  ['cozy', /\b(acogedor[a]?|reconfortante|entrañable)\b/iu, { warmth: 26, tension: -12 }],
  ['tender', /\b(ternura|tierno|tierna)\b/iu, { warmth: 14, emotion: 12 }],
  ['funny', /\b(risas|humor|comedia|hilarante)\b/iu, { warmth: 10 }],
  ['romantic', /\b(se enamora[n]?|historia de amor|romance|atracci[oó]n mutua)\b/iu, { emotion: 18 }],
  ['emotional', /\b(duelo|dolorosa p[eé]rdida|segunda oportunidad|reconciliarse)\b/iu, { emotion: 20 }],
  ['immersive', /\b(reino[s]?|mundos? de fantas[ií]a|imperios?|tierra olvidada|universo)\b/iu, { immersion: 18 }],
  ['hopeful', /\b(esperanza|esperanzador[a]?|volver a empezar)\b/iu, { warmth: 14 }],
  ['agile', /\b(contra reloj|contrarreloj|persecuci[oó]n)\b/iu, { pace: 18, tension: 14 }],
];

export function suggestFromSynopsis(synopsis) {
  const text = String(synopsis ?? '').trim();
  const atmosphere = { pace: 50, tension: 50, darkness: 50, warmth: 50, emotion: 50, immersion: 50 };
  const vibes = [];
  for (const [vibe, evidence, changes] of RULES) {
    if (!evidence.test(text)) continue;
    if (vibes.length < 4) vibes.push(vibe);
    for (const [key, delta] of Object.entries(changes)) {
      atmosphere[key] = Math.max(0, Math.min(100, atmosphere[key] + delta));
    }
  }
  return { vibes, atmosphere };
}
