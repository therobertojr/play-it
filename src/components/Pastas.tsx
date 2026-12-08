import { useMemo, useState } from "react";
import { PASTAS_EXEMPLO } from "../lib/exemplo";

/**
 * Pastas — atalhos para as pastas registadas (músicas, vinhetas,
 * comerciais, trilhas, hora certa, textos), com busca instantânea
 * por nome, código ou tipo. Filosofia do Áudio Master (§2.3):
 * "a pasta é a verdade" — não há cadastro de áudio obrigatório.
 *
 * No MVP as pastas são as de exemplo; o registo real de pastas
 * (Make It! / configuração do Play It!) grava em SQLite + pastas.json
 * (guia §7) e chega numa fatia seguinte.
 */
export default function Pastas() {
  const [busca, setBusca] = useState("");

  const filtradas = useMemo(() => {
    const termo = busca.trim().toLowerCase();
    if (!termo) return PASTAS_EXEMPLO;
    return PASTAS_EXEMPLO.filter((pasta) =>
      `${pasta.codigo} ${pasta.nome} ${pasta.caminho} ${pasta.tipo}`
        .toLowerCase()
        .includes(termo),
    );
  }, [busca]);

  return (
    <section className="painel" aria-label="Pastas">
      <h2>Pastas</h2>
      <input
        className="busca"
        type="search"
        placeholder="Buscar pasta por nome, código ou tipo…"
        value={busca}
        onChange={(evento) => setBusca(evento.target.value)}
        aria-label="Buscar pastas"
      />
      {filtradas.length === 0 ? (
        <p style={{ color: "var(--texto-fraco)" }}>
          Nenhuma pasta corresponde a “{busca}”.
        </p>
      ) : (
        <ul className="lista">
          {filtradas.map((pasta) => (
            <li key={pasta.codigo} className="pasta-item">
              <span>
                <b>{pasta.nome}</b> <small>({pasta.codigo} · {pasta.tipo})</small>
              </span>
              <code>{pasta.caminho}</code>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
