export type ScenarioOut = {
  name: string;
  tick_h: number;
  regions: { id: string; terrain: string }[];
  corridors: { id: string; from: string; to: string; type: string; capacity: number }[];
};

export type CreateGameResp = { game_id: string; player_id: string; token: string; };
export type JoinGameResp = { game_id: string; player_id: string; token: string; };

export type Cop = {
  turn: number;
  regions: Record<string, {
    pol: string; soc: string; mil: string;
    pol_trend: string; soc_trend: string; mil_trend: string;
  }>;
  corridors: Record<string, { log: string; access: string }>;
  insight: { intel_quality: "low" | "medium" | "high"; prediction_quality: "low" | "medium" | "high" };
  turn_hash: string;
};

const BASE = (import.meta as any).env?.VITE_SIMD_BASE ?? `${location.protocol}//${location.hostname}:8080`;

export async function getScenario(): Promise<ScenarioOut> {
  const r = await fetch(`${BASE}/v1/scenario`);
  if (!r.ok) throw new Error(`scenario: ${r.status}`);
  return r.json();
}

export async function createGame(player_id: string): Promise<CreateGameResp> {
  const r = await fetch(`${BASE}/v1/games`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ player_id })
  });
  if (!r.ok) throw new Error(`createGame: ${r.status}`);
  return r.json();
}

export async function joinGame(game_id: string, player_id: string): Promise<JoinGameResp> {
  const r = await fetch(`${BASE}/v1/games/${game_id}/join`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ player_id })
  });
  if (!r.ok) throw new Error(`joinGame: ${r.status}`);
  return r.json();
}

export async function submitOrders(game_id: string, token: string, envelope: any): Promise<void> {
  const r = await fetch(`${BASE}/v1/games/${game_id}/orders`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token, envelope })
  });
  const txt = await r.text();
  if (!r.ok) throw new Error(`submitOrders: ${r.status} ${txt}`);
}

export async function advance(game_id: string, token: string): Promise<number> {
  const r = await fetch(`${BASE}/v1/games/${game_id}/advance`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token })
  });
  if (!r.ok) throw new Error(`advance: ${r.status}`);
  const j = await r.json();
  return j.turn as number;
}

export async function getCop(game_id: string, token: string): Promise<Cop> {
  const r = await fetch(`${BASE}/v1/games/${game_id}/cop`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token })
  });
  if (!r.ok) throw new Error(`cop: ${r.status}`);
  return r.json();
}
