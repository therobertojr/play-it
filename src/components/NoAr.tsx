import { NO_AR_EXEMPLO } from "../lib/exemplo";
import type { EstadoMotor } from "../lib/api";

interface Propriedades {
  /** "true" enquanto o backend não responde: os dados são de exemplo. */
  modoExemplo: boolean;
  /** Estado real do motor (null = ainda sem backend). */
  estado: EstadoMotor | null;
  /** Só leitura (sem sessão, ou Visitante): os botões de ação ficam desabilitados. */
  somenteLeitura: boolean;
  aoPular: () => void;
  aoRegistar: () => void;
  aoPausarRetomar: () => void;
  aoParar: () => void;
}

function formatarMs(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutos = Math.floor(total / 60);
  const segundos = total % 60;
  return `${String(minutos).padStart(2, "0")}:${String(segundos).padStart(2, "0")}`;
}

function formatarHoraFim(restanteMs: number | null): string {
  if (restanteMs === null) return "—";
  const fim = new Date(Date.now() + restanteMs);
  return fim.toLocaleTimeString("pt-BR", { hour12: false });
}

/**
 * Painel "No Ar" — a faixa atual, grande, como no Player do Ar:
 * selo NO AR, título, artista, decorrido/restante/hora de fim,
 * barra de progresso, VU L/R simples e o próximo explícito.
 * O VU é indicativo (o motor ainda não expõe nível real por canal).
 */
export default function NoAr({
  modoExemplo,
  estado,
  somenteLeitura,
  aoPular,
  aoRegistar,
  aoPausarRetomar,
  aoParar,
}: Propriedades) {
  const tituloSoLeitura =
    "Só leitura — inicie sessão como Operador ou Administrador para operar o ar.";
  if (!estado || modoExemplo) {
    const noAr = NO_AR_EXEMPLO;
    const percentagem = Math.round(
      (noAr.decorridoSegundos / noAr.duracaoSegundos) * 100,
    );
    return (
      <section className="painel painel-no-ar" aria-label="No ar">
        <div className="no-ar-cabecalho">
          <h2>No Ar</h2>
          <span className="selo-no-ar">● NO AR</span>
        </div>
        <p className="no-ar-titulo">{noAr.titulo}</p>
        <p className="no-ar-artista">{noAr.artista}</p>
        <div className="no-ar-tempos">
          <span>
            Decorrido <b>{noAr.decorrido}</b>
          </span>
          <span>
            Restante <b>{noAr.restante}</b>
          </span>
          <span>
            Fim às <b>{formatarHoraFim(noAr.duracaoSegundos * 1000 - noAr.decorridoSegundos * 1000)}</b>
          </span>
        </div>
        <div
          className="barra-progresso"
          role="progressbar"
          aria-valuenow={percentagem}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <div style={{ width: `${percentagem}%` }} />
        </div>
        <div className="vu vu-ativo" aria-hidden="true">
          <div className="vu-linha">
            L <div className="vu-barra"><div className="vu-nivel" /></div>
          </div>
          <div className="vu-linha">
            R <div className="vu-barra"><div className="vu-nivel" /></div>
          </div>
        </div>
        <p className="no-ar-proxima">
          Próximo: <b>{noAr.proxima}</b>
        </p>
        <div className="acoes">
          <button
            className="botao botao-primario"
            onClick={aoPular}
            disabled={somenteLeitura}
            title={somenteLeitura ? tituloSoLeitura : undefined}
          >
            Pular
          </button>
          <button
            className="botao"
            onClick={aoRegistar}
            disabled={somenteLeitura}
            title={somenteLeitura ? tituloSoLeitura : undefined}
          >
            Registar execução
          </button>
        </div>
        {modoExemplo && (
          <p className="aviso" style={{ marginTop: 12 }}>
            Modo de exemplo: o motor de áudio ainda não está ligado — os
            tempos acima são simulados.
          </p>
        )}
      </section>
    );
  }

  const atual = estado.atual;
  const duracao = atual?.duracao_ms ?? null;
  const percentagem =
    duracao && duracao > 0
      ? Math.min(100, Math.round((estado.posicao_ms / duracao) * 100))
      : 0;
  const selo = estado.emergencia_ativa
    ? "● EMERGÊNCIA"
    : estado.pausa_manual
      ? "❚❚ PAUSA MANUAL"
      : estado.pausado
        ? "PAUSADO"
        : estado.tocando
          ? "● NO AR"
          : "○ PARADO";
  const classeSelo = estado.emergencia_ativa || estado.tocando
    ? ""
    : estado.pausa_manual || estado.pausado
      ? "pausado"
      : "parado";

  return (
    <section className="painel painel-no-ar" aria-label="No ar">
      <div className="no-ar-cabecalho">
        <h2>No Ar</h2>
        <span className={`selo-no-ar ${classeSelo}`}>{selo}</span>
      </div>
      <p className="no-ar-titulo">{atual ? atual.titulo : "Sem item no ar"}</p>
      <p className="no-ar-artista">
        {atual
          ? `${atual.tipo} · origem: ${atual.origem}`
          : "Carregue o mapa do dia."}
      </p>
      <div className="no-ar-tempos">
        <span>
          Decorrido <b>{formatarMs(estado.posicao_ms)}</b>
        </span>
        <span>
          Restante{" "}
          <b>
            {estado.restante_ms !== null ? formatarMs(estado.restante_ms) : "—"}
          </b>
        </span>
        <span>
          Fim às <b>{formatarHoraFim(estado.restante_ms)}</b>
        </span>
      </div>
      <div
        className="barra-progresso"
        role="progressbar"
        aria-valuenow={percentagem}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <div style={{ width: `${percentagem}%` }} />
      </div>
      <div className={`vu ${estado.tocando && !estado.pausado ? "vu-ativo" : ""}`} aria-hidden="true">
        <div className="vu-linha">
          L <div className="vu-barra"><div className="vu-nivel" /></div>
        </div>
        <div className="vu-linha">
          R <div className="vu-barra"><div className="vu-nivel" /></div>
        </div>
      </div>
      <p className="no-ar-proxima">
        Próximo:{" "}
        <b>{estado.proximo ? estado.proximo.titulo : "—"}</b>
        {estado.proximo?.duracao_ms
          ? ` · ${formatarMs(estado.proximo.duracao_ms)}`
          : ""}
      </p>
      {estado.silencio_ms > 0 && (
        <p className="aviso" style={{ marginTop: 8 }}>
          Silêncio: {(estado.silencio_ms / 1000).toFixed(1)} s
          {estado.emergencia_ativa ? " — lista de emergência ativa." : "."}
        </p>
      )}
      {estado.pausa_manual && (
        <p className="aviso" style={{ marginTop: 8 }}>
          Pausa manual — a programação está parada (silêncio) até a pausa
          ser pulada (Pular). Tocar não fura a pausa.
        </p>
      )}
      {estado.avisos_agenda && estado.avisos_agenda.length > 0 && (
        <div style={{ marginTop: 8 }}>
          {estado.avisos_agenda.map((aviso, i) => (
            <p key={i} className="aviso" style={{ marginTop: 4 }}>
              {aviso}
            </p>
          ))}
        </div>
      )}
      <div className="acoes">
        <button
          className="botao botao-primario"
          onClick={aoPular}
          disabled={somenteLeitura}
          title={somenteLeitura ? tituloSoLeitura : undefined}
        >
          Pular
        </button>
        <button
          className="botao"
          onClick={aoPausarRetomar}
          disabled={somenteLeitura}
          title={somenteLeitura ? tituloSoLeitura : undefined}
        >
          {estado.pausado ? "Retomar" : "Pausar"}
        </button>
        <button
          className="botao"
          onClick={aoParar}
          disabled={somenteLeitura}
          title={somenteLeitura ? tituloSoLeitura : undefined}
        >
          Parar
        </button>
        <button
          className="botao"
          onClick={aoRegistar}
          disabled={somenteLeitura}
          title={somenteLeitura ? tituloSoLeitura : undefined}
        >
          Registar execução
        </button>
      </div>
    </section>
  );
}
