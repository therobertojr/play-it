// Barra de ferramentas do Play It! — só os controlos de transporte
// ficam fixos e visíveis (Tocar, Pausar/Retomar, Pular, Parar); todas
// as outras ações vivem no botão "Menu", num menu suspenso agrupado
// por secção. Nada some: cada ação do menu chama o mesmo callback
// que o botão antigo chamava, com os mesmos estados disabled e
// títulos.

import { useEffect, useRef, useState } from "react";
import { TEMAS_EMBUTIDOS, TEMA_PERSONALIZADO_ID } from "../lib/tema";
import Icone from "./Icone";
import "./ToolbarMenu.css";

interface Propriedades {
  tocando: boolean;
  pausado: boolean;
  audioLigado: boolean;
  gravandoMix: boolean;
  travado: boolean;
  gestorVisivel: boolean;
  tema: string;
  /**
   * Só leitura (sem sessão, ou sessão de Visitante): todas as ações
   * de escrita ficam desabilitadas e explicam porquê no título.
   */
  somenteLeitura: boolean;
  /** Espaço = Passar (P0-2): com `false`, o Espaço não avança. */
  espacoPassar: boolean;
  aoMudarEspacoPassar: (ligado: boolean) => void;
  aoMudarTema: (tema: string) => void;
  aoPersonalizarTema: () => void;
  aoTocar: () => void;
  aoPausarRetomar: () => void;
  aoPular: () => void;
  aoParar: () => void;
  aoCarregarMapa: () => void;
  aoEscolherPastaBase: () => void;
  aoLimparFila: () => void;
  aoLigarDesligarAudio: () => void;
  aoGravarMix: () => void;
  aoRenderizarOffline: () => void;
  aoRegistar: () => void;
  /** Diálogo interactivo do Registrar (P0-7): registar um ficheiro
   * com tipo, código e validade — não confundir com "Registar
   * execução" (log do que foi ao ar). */
  aoRegistarFicheiro: () => void;
  aoReiniciarInterface: () => void;
  aoTravarDestravar: () => void;
  aoMostrarGestor: () => void;
  aoReporLayout: () => void;
}

export default function Toolbar(p: Propriedades) {
  const tituloSoLeitura =
    "Só leitura — inicie sessão como Operador ou Administrador para operar o ar.";
  const [menuAberto, setMenuAberto] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  // Fechar o menu ao premir Escape ou ao clicar fora dele.
  useEffect(() => {
    if (!menuAberto) return;
    const aoTecla = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenuAberto(false);
    };
    const aoCliqueFora = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuAberto(false);
      }
    };
    document.addEventListener("keydown", aoTecla);
    document.addEventListener("mousedown", aoCliqueFora);
    return () => {
      document.removeEventListener("keydown", aoTecla);
      document.removeEventListener("mousedown", aoCliqueFora);
    };
  }, [menuAberto]);

  // Escolher um item do menu fecha-o e chama o callback original.
  const escolher = (acao: () => void) => () => {
    setMenuAberto(false);
    acao();
  };

  return (
    <div className="toolbar" role="toolbar" aria-label="Barra de ferramentas">
      <button
        className="botao botao-primario"
        onClick={p.aoTocar}
        disabled={(p.tocando && !p.pausado) || p.somenteLeitura}
        title={p.somenteLeitura ? tituloSoLeitura : undefined}
      >
        <Icone nome="play" /> Tocar
      </button>
      <button
        className="botao"
        onClick={p.aoPausarRetomar}
        disabled={p.somenteLeitura}
        title={p.somenteLeitura ? tituloSoLeitura : undefined}
      >
        <Icone nome="pause" /> {p.pausado ? "Retomar" : "Pausar"}
      </button>
      <button
        className="botao"
        onClick={p.aoPular}
        disabled={p.somenteLeitura}
        title={p.somenteLeitura ? tituloSoLeitura : undefined}
      >
        <Icone nome="skip" /> Pular
      </button>
      <button
        className="botao"
        onClick={p.aoParar}
        disabled={p.somenteLeitura}
        title={p.somenteLeitura ? tituloSoLeitura : undefined}
      >
        <Icone nome="stop" /> Parar
      </button>
      <div className="toolbar-menu" ref={menuRef}>
        <button
          className="botao toolbar-menu-botao"
          type="button"
          aria-haspopup="menu"
          aria-expanded={menuAberto}
          onClick={() => setMenuAberto((aberto) => !aberto)}
        >
          Menu <span className="toolbar-menu-seta" aria-hidden="true" />
        </button>
        {menuAberto && (
          <div className="toolbar-menu-lista" role="menu" aria-label="Menu da barra de ferramentas">
            <div className="toolbar-menu-seccao" role="presentation">Mapa e fila</div>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoCarregarMapa)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : "Escolher o ficheiro .txt do mapa do dia no seletor de ficheiros"}
            >
              Carregar mapa
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoEscolherPastaBase)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : "Escolher a pasta base da rádio (com Mapas/, Musicas/, Comerciais/…)"}
            >
              Pasta base…
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoLimparFila)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : undefined}
            >
              Limpar fila
            </button>
            <div className="toolbar-menu-seccao" role="presentation">Áudio</div>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoLigarDesligarAudio)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : undefined}
            >
              {p.audioLigado ? "Desligar áudio" : "Ligar áudio"}
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoGravarMix)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : undefined}
            >
              {p.gravandoMix ? "● A gravar mix…" : "Gravar mix"}
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoRenderizarOffline)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : undefined}
            >
              Render offline
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoRegistar)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : undefined}
            >
              Registar execução
            </button>
            <div className="toolbar-menu-seccao" role="presentation">Registo</div>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoRegistarFicheiro)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : "Registar um ficheiro (comercial, vinheta, música…) com tipo, código e validade — a cópia vai para a pasta de Entrada"}
            >
              Registar ficheiro…
            </button>
            <div className="toolbar-menu-seccao" role="presentation">Interface</div>
            <label
              className="toolbar-menu-tema"
              title="Com esta opção ligada, a barra de espaços avança para o próximo áudio (Passar). Desligada, o Espaço não faz nada — use o botão Pular."
            >
              <input
                type="checkbox"
                checked={p.espacoPassar}
                onChange={(e) => p.aoMudarEspacoPassar(e.target.checked)}
              />
              Espaço = Passar
            </label>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoReiniciarInterface)}
              title="Re-lê o estado do motor e o mapa sem parar o áudio nem limpar a fila"
            >
              <Icone nome="refresh" /> Reiniciar interface
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoMostrarGestor)}
            >
              {p.gestorVisivel ? "Esconder Gestor" : "Gestor"}
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoTravarDestravar)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : p.travado ? "Destravar o layout para mover/ocultar painéis" : "Travar o layout: mover/ocultar painéis fica desabilitado"}
            >
              {p.travado ? <Icone nome="lock" /> : <Icone nome="lock-open" />}
              {p.travado ? "Layout travado — destravar" : "Travar layout"}
            </button>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoReporLayout)}
              disabled={p.travado || p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : "Repõe a ordem e a visibilidade originais dos painéis"}
            >
              Repor layout
            </button>
            <div className="toolbar-menu-seccao" role="presentation">Tema</div>
            <div className="toolbar-menu-tema">
              <label htmlFor="seletor-tema">Tema</label>
              <select
                id="seletor-tema"
                value={p.tema}
                onChange={(e) => {
                  setMenuAberto(false);
                  p.aoMudarTema(e.target.value);
                }}
                disabled={p.somenteLeitura}
                title={p.somenteLeitura ? tituloSoLeitura : "Tema da interface — claro por omissão"}
              >
                {TEMAS_EMBUTIDOS.map((tema) => (
                  <option key={tema.id} value={tema.id} title={tema.descricao}>
                    {tema.rotulo}
                  </option>
                ))}
                <option value={TEMA_PERSONALIZADO_ID}>Personalizado</option>
              </select>
            </div>
            <button
              className="toolbar-menu-item"
              role="menuitem"
              onClick={escolher(p.aoPersonalizarTema)}
              disabled={p.somenteLeitura}
              title={p.somenteLeitura ? tituloSoLeitura : undefined}
            >
              Personalizar cores
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
