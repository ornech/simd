import React, { useEffect, useMemo, useRef } from "react";
import cytoscape, { Core } from "cytoscape";
import type { ScenarioOut, Cop } from "./api";
import { polValue, socRiskValue, milValue, trendGlyph, clamp01 } from "./ui";

type Props = {
  scenario: ScenarioOut;
  cop: Cop | null;
  selected: string | null;
  onSelect: (id: string | null) => void;
};

function computeNodeData(id: string, terrain: string, cop: Cop | null) {
  const r = cop?.regions?.[id];
  const pol = r?.pol ?? "low";
  const soc = r?.soc ?? "calm";
  const mil = r?.mil ?? "low";

  const pv = polValue(pol);
  const sv = socRiskValue(soc);
  const mv = milValue(mil);

  // jauge dominante affichée sur la carte : SOC risk (lecture “danger”)
  const gauge = clamp01(sv);

  const pT = r?.pol_trend ?? "flat";
  const sT = r?.soc_trend ?? "flat";
  const mT = r?.mil_trend ?? "flat";

  const suffix = `P${trendGlyph(pT)} S${trendGlyph(sT)} M${trendGlyph(mT)}`;

  return { id, label: `${id}\n${suffix}`, terrain, pol, soc, mil, pv, sv, mv, gauge };
}

export function GraphView({ scenario, cop, selected, onSelect }: Props) {
  const ref = useRef<HTMLDivElement | null>(null);
  const cyRef = useRef<Core | null>(null);

  const elements = useMemo(() => {
    const nodes = scenario.regions.map(r => ({
      data: computeNodeData(r.id, r.terrain, cop)
    }));
    const edges = scenario.corridors.map(e => ({ data: { id: e.id, source: e.from, target: e.to } }));
    return [...nodes, ...edges];
  }, [scenario, cop]);

  useEffect(() => {
    if (!ref.current) return;

    const cy = cytoscape({
      container: ref.current,
      elements,
      layout: { name: "cose", animate: false },
      style: [
        { selector: "node", style: {
          "label": "data(label)",
          "text-valign": "center",
          "text-halign": "center",
          "text-wrap": "wrap",
          "font-size": 14,
          "border-width": "mapData(gauge, 0, 1, 3, 12)",
          "border-color": "#222",
          "width": 96,
          "height": 72,
          "background-color": "#e5e5e5"
        }},
        { selector: "node:selected", style: { "border-width": 7 } },
        { selector: "edge", style: {
          "curve-style": "haystack",
          "width": 2,
          "line-color": "#999",
          "opacity": 0.9
        }}
      ]
    });

    cy.on("tap", "node", (evt) => onSelect(evt.target.id()));
    cy.on("tap", (evt) => { if (evt.target === cy) onSelect(null); });

    cy.fit(undefined, 20);
    cy.center();

    cyRef.current = cy;
    return () => cy.destroy();
  }, [elements, onSelect]);

  useEffect(() => {
    const cy = cyRef.current;
    if (!cy) return;

    scenario.regions.forEach(r => {
      const n = cy.getElementById(r.id);
      const d = computeNodeData(r.id, r.terrain, cop);
      n.data(d);
    });

    cy.nodes().unselect();
    if (selected) {
      const n = cy.getElementById(selected);
      if (n) n.select();
    }
  }, [scenario, cop, selected]);

  return <div ref={ref} style={{ width: "100%", height: "100%", border: "1px solid #ccc" }} />;
}
