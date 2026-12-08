import { useState } from "react";
import { BOTONEIRA_EXEMPLO } from "../lib/exemplo";

/**
 * Botoneira (QuickStart) — abas por utilizador, botões com cor.
 * Dispara sem parar o ar (no MVP, regista a intenção na fila; o disparo
 * de áudio real chega com o motor do Prompt 2).
 */
export default function Botoneira({
  aoDisparar,
}: {
  aoDisparar: (rotulo: string, tipo: string) => void;
}) {
  const abas = Object.keys(BOTONEIRA_EXEMPLO);
  const [abaAtiva, setAbaAtiva] = useState(abas[0]);

  return (
    <section className="painel" aria-label="Botoneira">
      <h2>Botoneira</h2>
      <div className="abas" role="tablist">
        {abas.map((aba) => (
          <button
            key={aba}
            role="tab"
            aria-selected={aba === abaAtiva}
            className={`aba ${aba === abaAtiva ? "ativa" : ""}`}
            onClick={() => setAbaAtiva(aba)}
          >
            {aba}
          </button>
        ))}
      </div>
      <div className="botoneira-grade">
        {BOTONEIRA_EXEMPLO[abaAtiva].map((botao) => (
          <button
            key={botao.rotulo}
            className={`botao-botoneira cor-${botao.cor}`}
            onClick={() => aoDisparar(botao.rotulo, botao.detalhe.toLowerCase())}
            title={`${botao.rotulo} — dispara sem parar o ar`}
          >
            {botao.rotulo}
            <small>{botao.detalhe}</small>
          </button>
        ))}
      </div>
    </section>
  );
}
