import React, { useEffect, useMemo, useState } from "react";
import { advance, createGame, getCop, getScenario, joinGame, submitOrders, type Cop, type ScenarioOut } from "./api";
import { GraphView } from "./GraphView";

type Session = { game_id: string; token: string; player_id: string };

const MEANS = ["FORCE","CYBER","INFO","ECO","INST"] as const;
const LAYERS = ["POL","SOC","LOG","MIL","INT"] as const;
const INTENSITY = ["Low","Medium","High"] as const;

export function App() {
  const [scenario, setScenario] = useState<ScenarioOut | null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [cop, setCop] = useState<Cop | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [pending, setPending] = useState<any[]>([]);
  const [err, setErr] = useState<string | null>(null);

  const [means, setMeans] = useState<(typeof MEANS)[number]>("INFO");
  const [layer, setLayer] = useState<(typeof LAYERS)[number]>("SOC");
  const [intensity, setIntensity] = useState<(typeof INTENSITY)[number]>("Medium");

  // multi-joueurs : si URL contient ?join=<game_id>&player=B => join la partie
  const joinParams = useMemo(() => {
    const u = new URL(location.href);
    const gid = u.searchParams.get("join");
    const pid = u.searchParams.get("player");
    return { gid, pid };
  }, []);

  useEffect(() => {
    (async () => {
      try {
        setScenario(await getScenario());
      } catch (e: any) {
        setErr(String(e?.message ?? e));
      }
    })();
  }, []);

  async function ensureSession() {
    if (!scenario || session) return;

    if (joinParams.gid && joinParams.pid) {
      const j = await joinGame(joinParams.gid, joinParams.pid);
      const sess = { game_id: j.game_id, token: j.token, player_id: j.player_id };
      setSession(sess);
      setCop(await getCop(sess.game_id, sess.token));
      return;
    }

    const s = await createGame("A");
    const sess = { game_id: s.game_id, token: s.token, player_id: s.player_id };
    setSession(sess);
    setCop(await getCop(sess.game_id, sess.token));
  }

  useEffect(() => {
    (async () => {
      try {
        if (scenario && !session) await ensureSession();
      } catch (e: any) {
        setErr(String(e?.message ?? e));
      }
    })();
  }, [scenario]);

  const currentTurn = cop?.turn ?? 0;

  const selectedInfo = useMemo(() => {
    if (!selected || !cop) return null;
    const r = cop.regions[selected];
    if (!r) return null;
    return {
      node: selected,
      pol: r.pol, soc: r.soc, mil: r.mil,
      pol_trend: r.pol_trend, soc_trend: r.soc_trend, mil_trend: r.mil_trend,
      insight: cop.insight
    };
  }, [selected, cop]);

  async function submitAndAdvance() {
    if (!session) return;
    setErr(null);
    try {
      await submitOrders(session.game_id, session.token, { turn: currentTurn, orders: pending });
      await advance(session.game_id, session.token);
      setCop(await getCop(session.game_id, session.token));
      setPending([]);
    } catch (e: any) {
      setErr(String(e?.message ?? e));
    }
  }

  function addApplyMeans() {
    if (!selected) return;
    setPending(p => [...p, { type: "apply_means", region: selected, means, layer, intensity }]);
  }

  if (!scenario) return <div style={{ padding: 16 }}>Loading... {err ? <pre>{err}</pre> : null}</div>;

  return (
    <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 1fr) 420px", gap: 12, padding: 12, fontFamily: "system-ui, sans-serif", width: "100%", maxWidth: "100vw", height: "100vh", overflow: "hidden" }}>
      <div style={{ height: "calc(100vh - 24px)", overflow: "hidden" }}>

	<GraphView scenario={scenario} cop={cop} selected={selected} onSelect={setSelected} />
        <div style={{ marginTop: 8, display: "flex", gap: 10, alignItems: "center" }}>
          <div>Turn: <b>{currentTurn}</b></div>
          <div style={{ fontSize: 12, opacity: 0.8 }}>game: <b>{session?.game_id?.slice(0, 8) ?? "-"}</b></div>
          <div style={{ fontSize: 12, opacity: 0.8 }}>hash: {cop?.turn_hash?.slice(0, 12) ?? "-"}</div>
        </div>
      </div>

      <div style={{ border: "1px solid #ccc", padding: 12, height: "calc(100vh - 24px)", overflow: "auto" }}>
        <div style={{ marginBottom: 10 }}>
          <div><b>{scenario.name}</b></div>
          <div style={{ fontSize: 12, opacity: 0.85 }}>tick: {scenario.tick_h}h</div>
          <div style={{ fontSize: 12, opacity: 0.85 }}>intel: {cop?.insight?.intel_quality ?? "?"} | prediction: {cop?.insight?.prediction_quality ?? "?"}</div>
        </div>

        <div style={{ marginBottom: 10 }}>
          <div>Selected node: <b>{selected ?? "-"}</b></div>
          <pre style={{ fontSize: 12, background: "#f7f7f7", padding: 8, overflow: "auto" }}>
{selectedInfo ? JSON.stringify(selectedInfo, null, 2) : "click a node"}
          </pre>
        </div>

        <div style={{ marginBottom: 10, borderTop: "1px solid #eee", paddingTop: 10 }}>
          <div style={{ marginBottom: 6 }}><b>Actions</b> (couples means/layer invalides rejetés par le serveur)</div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
            <label>
              Means
              <select value={means} onChange={(e) => setMeans(e.target.value as any)} style={{ width: "100%" }}>
                {MEANS.map(m => <option key={m} value={m}>{m}</option>)}
              </select>
            </label>

            <label>
              Layer
              <select value={layer} onChange={(e) => setLayer(e.target.value as any)} style={{ width: "100%" }}>
                {LAYERS.map(l => <option key={l} value={l}>{l}</option>)}
              </select>
            </label>

            <label>
              Intensity
              <select value={intensity} onChange={(e) => setIntensity(e.target.value as any)} style={{ width: "100%" }}>
                {INTENSITY.map(i => <option key={i} value={i}>{i}</option>)}
              </select>
            </label>

            <button disabled={!selected} onClick={addApplyMeans}>+ Queue apply_means</button>
          </div>
        </div>

        <div style={{ marginBottom: 10, borderTop: "1px solid #eee", paddingTop: 10 }}>
          <div>Pending orders ({pending.length}):</div>
          <pre style={{ fontSize: 12, background: "#f7f7f7", padding: 8, overflow: "auto", maxHeight: 220 }}>
{pending.length ? JSON.stringify(pending, null, 2) : "[]"}
          </pre>
          <button disabled={pending.length === 0} onClick={submitAndAdvance}>Submit + Advance 1 turn</button>
        </div>

        {err ? <pre style={{ color: "crimson", whiteSpace: "pre-wrap" }}>{err}</pre> : null}

        <div style={{ marginTop: 12, fontSize: 12, opacity: 0.85 }}>
          <div><b>Multi-joueurs</b></div>
          <div>Créer une partie = /v1/games (retourne game_id). Rejoindre = /v1/games/&lt;id&gt;/join.</div>
          <div>UI: ouvrir <code>?join=&lt;game_id&gt;&amp;player=B</code> pour rejoindre.</div>
        </div>
      </div>
    </div>
  );
}

