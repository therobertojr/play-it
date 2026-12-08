// SeletorTema — personalização de cores do Play It!
//
// O operador escolhe os papéis de cor Material (primary,
// primary-container, secondary, tertiary, surface, surface-container,
// on-surface, on-surface-variant, outline, error) — não cores
// avulsas sem nome. Cada mudança aplica-se logo (o tema passa a
// "personalizado") e fica guardada junto ao layout
// (`playit-layout.json` + `localStorage`, ver `src/lib/tema.ts`).
// "Repor padrões" volta às cores do tema claro.

import {
  CAMPOS_PERSONALIZAVEIS,
  TEMA_PERSONALIZADO_OMISSAO,
  type TemaCores,
} from "../lib/tema";

interface Propriedades {
  cores: TemaCores;
  aoMudar: (cores: TemaCores) => void;
  aoFechar: () => void;
}

export default function SeletorTema({ cores, aoMudar, aoFechar }: Propriedades) {
  return (
    <section className="painel painel-tema" aria-label="Personalizar cores">
      <h2>Personalizar cores</h2>
      <div className="tema-campos">
        {CAMPOS_PERSONALIZAVEIS.map(({ chave, rotulo, papel }) => (
          <label key={chave} className="tema-campo">
            {rotulo} <code>({papel})</code>
            <input
              type="color"
              value={cores[chave]}
              aria-label={rotulo}
              onChange={(e) => aoMudar({ ...cores, [chave]: e.target.value.toUpperCase() })}
            />
            <code>{cores[chave]}</code>
          </label>
        ))}
      </div>
      <div className="tema-amostra" aria-label="Pré-visualização">
        <span className="amostra-painel">
          Painel — <span className="amostra-destaque">destaque</span> e texto normal
        </span>
        <span className="amostra-tonal">Aba ativa</span>
        <span className="amostra-no-ar">● NO AR</span>
        <span style={{ color: "var(--texto-fraco)" }}>
          Pré-visualização imediata — as cores já estão aplicadas à tela.
        </span>
      </div>
      <div className="acoes">
        <button
          type="button"
          className="botao"
          onClick={() => aoMudar({ ...TEMA_PERSONALIZADO_OMISSAO })}
        >
          Repor padrões
        </button>
        <button type="button" className="botao botao-primario" onClick={aoFechar}>
          Concluir
        </button>
      </div>
    </section>
  );
}
