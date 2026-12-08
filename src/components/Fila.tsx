import { FILA_EXEMPLO, type ItemFila } from "../lib/exemplo";

const ROTULOS: Record<ItemFila["tipo"], string> = {
  musica: "Música",
  comercial: "Comercial",
  vinheta: "Vinheta",
  hora_certa: "Hora certa",
  texto: "Texto",
};

/** Fila do dia — lista cronológica, com cor por tipo. */
export default function Fila({
  itens,
  aoCarregarMapa,
  aoLimpar,
}: {
  itens: ItemFila[];
  aoCarregarMapa: () => void;
  aoLimpar: () => void;
}) {
  const lista = itens.length > 0 ? itens : FILA_EXEMPLO;

  return (
    <section className="painel" aria-label="Fila do dia">
      <h2>Fila do dia</h2>
      <div className="acoes" style={{ marginTop: 0, marginBottom: 10 }}>
        <button className="botao" onClick={aoCarregarMapa}>
          Carregar mapa do dia (.txt)
        </button>
        <button className="botao" onClick={aoLimpar}>
          Limpar fila
        </button>
      </div>
      <ul className="lista">
        {lista.map((item, indice) => (
          <li key={`${item.hora}-${item.titulo}-${indice}`} className={indice === 0 ? "atual" : ""}>
            <span className="hora">{item.hora}</span>
            <span className={`etiqueta etiqueta-${item.tipo === "hora_certa" ? "hora-certa" : item.tipo}`}>
              {ROTULOS[item.tipo]}
            </span>
            <span>
              <b>{item.titulo}</b>
              <br />
              <small style={{ color: "var(--texto-fraco)" }}>{item.detalhe}</small>
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
