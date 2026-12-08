import { NO_AR_EXEMPLO } from "../lib/exemplo";

interface Propriedades {
  /** "true" enquanto o backend não responde: os dados são de exemplo. */
  modoExemplo: boolean;
  aoPular: () => void;
  aoRegistar: () => void;
}

/** Painel "No Ar" — a faixa atual, grande, como no Player do Ar. */
export default function NoAr({ modoExemplo, aoPular, aoRegistar }: Propriedades) {
  const noAr = NO_AR_EXEMPLO;
  const percentagem = Math.round(
    (noAr.decorridoSegundos / noAr.duracaoSegundos) * 100,
  );

  return (
    <section className="painel painel-no-ar" aria-label="No ar">
      <h2>No Ar</h2>
      <span className="selo-no-ar">● NO AR</span>
      <p className="no-ar-titulo">{noAr.titulo}</p>
      <p className="no-ar-artista">{noAr.artista}</p>
      <div className="no-ar-tempos">
        <span>
          Decorrido <b>{noAr.decorrido}</b>
        </span>
        <span>
          Restante <b>{noAr.restante}</b>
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
      <p className="no-ar-proxima">
        A seguir: <b>{noAr.proxima}</b>
      </p>
      <div className="acoes">
        <button className="botao botao-primario" onClick={aoPular}>
          Pular
        </button>
        <button className="botao" onClick={aoRegistar}>
          Registar execução
        </button>
      </div>
      {modoExemplo && (
        <p className="aviso" style={{ marginTop: 12 }}>
          Modo de exemplo: o motor de áudio (Prompt 2) ainda não está ligado —
          os tempos acima são simulados.
        </p>
      )}
    </section>
  );
}
