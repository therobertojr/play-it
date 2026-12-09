// Spaces — painel de botões de acesso rápido por abas (a botoneira).
//
// Cada botão dispara sem parar o ar — resolve o seu código (VH, 55,
// VHTVP1, …) para ficheiro e insere o item a seguir ao item atual.
// Botões criados no Gestor a partir de uma pasta disparam a pasta
// (sorteiam um ficheiro).
//
// Cada botão tem volume próprio (0–100%) e pode ser marcado como loop
// (trilhas): o volume e o loop valem quando o botão é disparado; se o
// áudio desse botão estiver no ar, a mudança aplica-se já.

import { useState } from "react";
import { SPACES_EXEMPLO, type BotaoBotoneira } from "../lib/exemplo";
import { chaveBotao } from "../lib/layout";
import Icone from "./Icone";

interface Propriedades {
  /** Botões criados no Gestor, por aba. */
  extras: Record<string, BotaoBotoneira[]>;
  volumes: Record<string, number>;
  loops: Record<string, boolean>;
  /** Só leitura (sem sessão, ou Visitante): disparar e os controlos ficam desabilitados. */
  somenteLeitura: boolean;
  aoDisparar: (botao: BotaoBotoneira, aba: string) => void;
  aoMudarVolume: (chave: string, volume: number) => void;
  aoMudarLoop: (chave: string, loop: boolean) => void;
}

export default function Spaces({
  extras,
  volumes,
  loops,
  somenteLeitura,
  aoDisparar,
  aoMudarVolume,
  aoMudarLoop,
}: Propriedades) {
  const abasBase = Object.keys(SPACES_EXEMPLO);
  const abasExtras = Object.keys(extras).filter((a) => extras[a].length > 0);
  const abas = [...abasBase, ...abasExtras.filter((a) => !abasBase.includes(a))];
  const [abaAtiva, setAbaAtiva] = useState(abas[0]);

  const botoes: BotaoBotoneira[] = [
    ...(SPACES_EXEMPLO[abaAtiva] ?? []),
    ...(extras[abaAtiva] ?? []),
  ];

  return (
    <section className="painel" aria-label="Spaces">
      <h2>Spaces</h2>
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
        {botoes.map((botao) => {
          const chave = chaveBotao(abaAtiva, botao.codigo);
          const volume = volumes[chave] ?? 100;
          const emLoop = loops[chave] ?? false;
          return (
            <div key={`${botao.rotulo}-${botao.codigo}`} className="botao-spaces">
              <button
                className={`botao-botoneira cor-${botao.cor}`}
                onClick={() => aoDisparar(botao, abaAtiva)}
                disabled={somenteLeitura}
                title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para disparar." : `${botao.rotulo} — dispara sem parar o ar`}
              >
                {botao.rotulo}
                <small>{botao.detalhe}</small>
              </button>
              <div className="spaces-controles">
                <label title="Volume deste botão (0–100%)">
                  Vol.
                  <input
                    type="range"
                    min={0}
                    max={100}
                    step={5}
                    value={volume}
                    aria-label={`Volume de ${botao.rotulo}`}
                    disabled={somenteLeitura}
                    onChange={(e) => aoMudarVolume(chave, Number(e.target.value))}
                  />
                  <span>{volume}%</span>
                </label>
                <button
                  type="button"
                  className={`botao-loop ${emLoop ? "ativo" : ""}`}
                  aria-pressed={emLoop}
                  disabled={somenteLeitura}
                  title={somenteLeitura ? "Só leitura — inicie sessão como Operador ou Administrador para mudar o loop." : emLoop ? "Em loop — clica para desligar o loop" : "Marcar como loop (repete até parar)"}
                  onClick={() => aoMudarLoop(chave, !emLoop)}
                >
                  <Icone nome="loop" /> {emLoop ? "Loop ligado" : "Loop"}
                </button>
              </div>
            </div>
          );
        })}
      </div>
      <p style={{ color: "var(--texto-fraco)", fontSize: 12, margin: "10px 0 0" }}>
        O volume e o loop valem quando o botão é disparado; se o áudio
        desse botão estiver no ar, a mudança aplica-se já. Novos botões
        criam-se no Gestor, a partir de uma pasta.
      </p>
    </section>
  );
}
