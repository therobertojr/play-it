// Barra de ferramentas do Play It! — todas as ações do operador num
// só sítio, fixa no topo. Antes os botões estavam espalhados pelos
// painéis (No Ar, Fila, Áudio e testes); agora estão aqui reunidos.

import { TEMAS_EMBUTIDOS, TEMA_PERSONALIZADO_ID } from "../lib/tema";
import Icone from "./Icone";

interface Propriedades {
  tocando: boolean;
  pausado: boolean;
  audioLigado: boolean;
  gravandoMix: boolean;
  travado: boolean;
  gestorVisivel: boolean;
  tema: string;
  aoMudarTema: (tema: string) => void;
  aoPersonalizarTema: () => void;
  aoTocar: () => void;
  aoPausarRetomar: () => void;
  aoPular: () => void;
  aoParar: () => void;
  aoCarregarMapa: () => void;
  aoLimparFila: () => void;
  aoLigarDesligarAudio: () => void;
  aoGravarMix: () => void;
  aoRenderizarOffline: () => void;
  aoRegistar: () => void;
  aoReiniciarInterface: () => void;
  aoTravarDestravar: () => void;
  aoMostrarGestor: () => void;
  aoReporLayout: () => void;
}

export default function Toolbar(p: Propriedades) {
  return (
    <div className="toolbar" role="toolbar" aria-label="Barra de ferramentas">
      <button className="botao botao-primario" onClick={p.aoTocar} disabled={p.tocando && !p.pausado}>
        <Icone nome="play" /> Tocar
      </button>
      <button className="botao" onClick={p.aoPausarRetomar}>
        <Icone nome="pause" /> {p.pausado ? "Retomar" : "Pausar"}
      </button>
      <button className="botao" onClick={p.aoPular}>
        <Icone nome="skip" /> Pular
      </button>
      <button className="botao" onClick={p.aoParar}>
        <Icone nome="stop" /> Parar
      </button>
      <span className="toolbar-separador" aria-hidden="true" />
      <button className="botao" onClick={p.aoCarregarMapa}>
        Carregar mapa
      </button>
      <button className="botao" onClick={p.aoLimparFila}>
        Limpar fila
      </button>
      <button className="botao" onClick={p.aoLigarDesligarAudio}>
        {p.audioLigado ? "Desligar áudio" : "Ligar áudio"}
      </button>
      <button className="botao" onClick={p.aoGravarMix}>
        {p.gravandoMix ? "● A gravar mix…" : "Gravar mix"}
      </button>
      <button className="botao" onClick={p.aoRenderizarOffline}>
        Render offline
      </button>
      <button className="botao" onClick={p.aoRegistar}>
        Registar execução
      </button>
      <span className="toolbar-separador" aria-hidden="true" />
      <button className="botao" onClick={p.aoReiniciarInterface} title="Re-lê o estado do motor e o mapa sem parar o áudio nem limpar a fila">
        <Icone nome="refresh" /> Reiniciar interface
      </button>
      <button className="botao" onClick={p.aoMostrarGestor}>
        {p.gestorVisivel ? "Esconder Gestor" : "Gestor"}
      </button>
      <button
        className="botao"
        onClick={p.aoTravarDestravar}
        title={p.travado ? "Destravar o layout para mover/ocultar painéis" : "Travar o layout: mover/ocultar painéis fica desabilitado"}
      >
        {p.travado ? <Icone nome="lock" /> : <Icone nome="lock-open" />}
        {p.travado ? "Layout travado — destravar" : "Travar layout"}
      </button>
      <button className="botao" onClick={p.aoReporLayout} disabled={p.travado} title="Repõe a ordem e a visibilidade originais dos painéis">
        Repor layout
      </button>
      <span className="toolbar-tema">
        <label htmlFor="seletor-tema">Tema</label>
        <select
          id="seletor-tema"
          value={p.tema}
          onChange={(e) => p.aoMudarTema(e.target.value)}
          title="Tema da interface — claro por omissão"
        >
          {TEMAS_EMBUTIDOS.map((tema) => (
            <option key={tema.id} value={tema.id} title={tema.descricao}>
              {tema.rotulo}
            </option>
          ))}
          <option value={TEMA_PERSONALIZADO_ID}>Personalizado</option>
        </select>
        <button className="botao" onClick={p.aoPersonalizarTema}>
          Personalizar cores
        </button>
      </span>
    </div>
  );
}
