import { EXECUTADOS_EXEMPLO, type BlocoExecutado } from "../lib/exemplo";
import { visualDoTipo } from "../lib/tema";

/**
 * Blocos Executados — auditoria instantânea do que já foi ao ar,
 * com a origem de cada item (programado / manual / excluído),
 * É a base do relatório do Record It!.
 *
 * Com backend, lê o log CSV do motor (`motor_log_csv`); sem ele,
 * mostra os blocos de exemplo.
 */

function dividirLinhaCsv(linha: string): string[] {
  const campos: string[] = [];
  let campo = "";
  let entreAspas = false;
  for (let i = 0; i < linha.length; i++) {
    const c = linha[i];
    if (entreAspas) {
      if (c === '"') {
        if (linha[i + 1] === '"') {
          campo += '"';
          i++;
        } else {
          entreAspas = false;
        }
      } else {
        campo += c;
      }
    } else if (c === '"') {
      entreAspas = true;
    } else if (c === ",") {
      campos.push(campo);
      campo = "";
    } else {
      campo += c;
    }
  }
  campos.push(campo);
  return campos;
}

/** Converte o CSV do log do motor em blocos executados. */
export function logCsvParaBlocos(csv: string): BlocoExecutado[] {
  const linhas = csv.split(/\r?\n/).filter((l) => l.trim() !== "");
  if (linhas.length < 2) return [];
  // Cabeçalho: started_at,ended_at,track_code,title_snapshot,
  // artist_snapshot,sha256_snapshot,item_type,origin,operator,aired,
  // cut_reason
  return linhas.slice(1).map((linha) => {
    const c = dividirLinhaCsv(linha);
    const hora = (c[0] ?? "").slice(11, 16) || "--:--";
    const tipoRaw = c[6] ?? "vinheta";
    const tipo = (tipoRaw === "hora_certa" ? "hora_certa" : tipoRaw) as BlocoExecutado["tipo"];
    const foiAoAr = c[9] === "true";
    const origem = (
      !foiAoAr ? "excluído" : c[7] === "manual" ? "manual" : "programado"
    ) as BlocoExecutado["origem"];
    return {
      hora,
      tipo,
      titulo: c[3] ?? "",
      origem,
    };
  });
}

export default function BlocosExecutados({
  logCsv,
}: {
  logCsv: string | null;
}) {
  const lista =
    logCsv !== null && logCsv.trim() !== ""
      ? logCsvParaBlocos(logCsv)
      : EXECUTADOS_EXEMPLO;

  return (
    <section className="painel" aria-label="Blocos executados">
      <h2>Blocos Executados</h2>
      {lista.length === 0 ? (
        <p style={{ color: "var(--texto-fraco)" }}>
          Nada foi ao ar ainda — carregue o mapa do dia e toque.
        </p>
      ) : (
        <ul className="lista lista-executados">
          {lista.map((item, indice) => {
            const visual = visualDoTipo(item.tipo);
            const classe =
              item.tipo === "hora_certa" ? "hora-certa" : item.tipo;
            return (
              <li key={`${item.hora}-${item.titulo}-${indice}`} className={`tipo-${item.tipo}`}>
                <span className="hora">{item.hora}</span>
                <span className={`etiqueta etiqueta-${classe}`} title={visual.rotulo}>
                  {visual.codigo}
                </span>
                <span>
                  <b>{item.titulo}</b>
                  <br />
                  <small style={{ color: "var(--texto-fraco)" }}>
                    Origem: {item.origem}
                  </small>
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
