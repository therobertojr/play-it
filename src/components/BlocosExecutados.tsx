import { EXECUTADOS_EXEMPLO } from "../lib/exemplo";

/**
 * Blocos Executados — auditoria instantânea do que já foi ao ar,
 * com a origem de cada item (programado / manual / excluído),
 * igual ao Áudio Master (guia §2.3). É a base do relatório do Record It!.
 */
export default function BlocosExecutados() {
  return (
    <section className="painel" aria-label="Blocos executados">
      <h2>Blocos Executados</h2>
      <ul className="lista">
        {EXECUTADOS_EXEMPLO.map((item, indice) => (
          <li key={`${item.hora}-${item.titulo}-${indice}`}>
            <span className="hora">{item.hora}</span>
            <span
              className={`etiqueta etiqueta-${
                item.tipo === "hora_certa" ? "hora-certa" : item.tipo
              }`}
            >
              {item.tipo === "hora_certa" ? "Hora certa" : item.tipo}
            </span>
            <span>
              <b>{item.titulo}</b>
              <br />
              <small style={{ color: "var(--texto-fraco)" }}>
                Origem: {item.origem}
              </small>
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
