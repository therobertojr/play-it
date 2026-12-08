// Gestor — cadastro de pastas de trabalho do Play It!
//
// É a nossa versão do utilitário de configuração de pastas dos sistemas
// de automação: regista as pastas do acervo (músicas, comerciais,
// vinhetas, trilhas, locuções, hora certa, temperatura, textos, pausa,
// comando) com título, categoria, código e ícone, e cria o atalho para
// o painel Spaces num só passo — sem reiniciar o programa.
//
// Regras:
// - Só operadores com papel de administrador criam/editam/removem
//   pastas. O login de operadores ainda não está ligado à UI, por isso
//   o modo de administrador é um interruptor provisório neste painel
//   (ver `docs/EXECUCAO.md`) — o gancho é o flag `admin`.
// - Remover só remove o cadastro: os ficheiros no disco ficam intactos.
// - O código é sugerido a partir do título e pode ser editado; vale a
//   mesma validação dos códigos personalizáveis (A–Z0–9, máx. 10,
//   sem colidir com VH/VHC/HC/TEMP nem com códigos existentes).
// - Os ícones vêm da pasta `Icones` da pasta base da rádio — é preciso
//   criar a pasta e lá pôr os ficheiros de imagem (.png, .ico, .svg).
// - Persistência em `pastas.json` na pasta base, o mesmo ficheiro que
//   o Make It! lê (aba “Cadastro de pastas”).
//
// Comportamento de cada categoria no ar (ver `docs/EXECUCAO.md`):
// músicas/comerciais sorteiam ou resolvem por código; vinheta entra em
// rodízio; trilha fica em loop; hora certa procura o ficheiro HHMM da
// hora atual; temperatura precisa de sensor externo (ainda não ligado);
// texto é só leitura ao vivo; pausa e comando ainda não executam nada
// no motor — ficam registados para uso futuro.

import { useEffect, useState } from "react";
import { listarIcones } from "../lib/api";
import type { PastaRegistada } from "../lib/exemplo";
import Icone from "./Icone";

export interface CategoriaPasta {
  id: string;
  rotulo: string;
  cor: string;
  comportamento: string;
}

export const CATEGORIAS: CategoriaPasta[] = [
  { id: "musica", rotulo: "Músicas", cor: "musica", comportamento: "Sorteio da pasta na grade e no mapa." },
  { id: "comercial", rotulo: "Comerciais", cor: "comercial", comportamento: "Ficheiros registados por código numérico; vão ao ar pelo mapa." },
  { id: "texto", rotulo: "Textos", cor: "texto", comportamento: "Só .txt/.rtf — leitura ao vivo, sem áudio." },
  { id: "vinheta", rotulo: "Vinhetas", cor: "vinheta", comportamento: "Sorteio com rodízio (evita repetição)." },
  { id: "trilha", rotulo: "Trilhas", cor: "trilha", comportamento: "Fica em loop até o operador parar; botão dos Spaces entra em loop." },
  { id: "locucao", rotulo: "Locuções", cor: "musica", comportamento: "Locuções gravadas; no motor, por agora, comporta-se como música (sorteio)." },
  { id: "hora_certa", rotulo: "Hora certa", cor: "hora", comportamento: "Procura o ficheiro HHMM.mp3 da hora atual." },
  { id: "temperatura", rotulo: "Temperatura", cor: "hora", comportamento: "Ficheiros por temperatura (ex.: 235.mp3); precisa de sensor externo — ainda não ligado." },
  { id: "pausa", rotulo: "Pausa", cor: "efeito", comportamento: "Insere uma pausa no bloco, sem áudio. Sem ação no motor, por agora." },
  { id: "comando", rotulo: "Comando", cor: "efeito", comportamento: "Guarda uma linha de comando (ex.: SAT ON). Execução ainda não implementada." },
];

const RESERVADOS = ["VH", "VHC", "HC", "TEMP"];

/** Sugestão de código a partir do título: maiúsculas, só A–Z0–9, máx. 10. */
export function sugerirCodigo(titulo: string): string {
  const limpo = titulo
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toUpperCase()
    .replace(/[^A-Z0-9]/g, "");
  return limpo.slice(0, 10) || "PASTA";
}

export function validarCodigo(
  codigo: string,
  pastas: PastaRegistada[],
  codigoAtual?: string,
): string | null {
  const limpo = codigo.trim().toUpperCase();
  if (!/^[A-Z0-9]{1,10}$/.test(limpo)) {
    return "O código tem de ter 1 a 10 caracteres, só letras A–Z e números 0–9.";
  }
  if (codigoAtual !== limpo && RESERVADOS.includes(limpo)) {
    return `O código ${limpo} é reservado (VH, VHC, HC, TEMP) — escolha outro.`;
  }
  if (
    codigoAtual !== limpo &&
    pastas.some((p) => p.codigo.toUpperCase() === limpo)
  ) {
    return `Já existe uma pasta com o código ${limpo}.`;
  }
  return null;
}

interface Propriedades {
  pastas: PastaRegistada[];
  aoMudarPastas: (pastas: PastaRegistada[]) => void;
  pastaBase: string;
  admin: boolean;
  aoMudarAdmin: (admin: boolean) => void;
  aoCriarAtalhoSpaces: (pasta: PastaRegistada) => void;
}

export default function Gestor({
  pastas,
  aoMudarPastas,
  pastaBase,
  admin,
  aoMudarAdmin,
  aoCriarAtalhoSpaces,
}: Propriedades) {
  const [titulo, setTitulo] = useState("");
  const [caminho, setCaminho] = useState("");
  const [categoria, setCategoria] = useState("musica");
  const [codigo, setCodigo] = useState("");
  const [codigoEditado, setCodigoEditado] = useState(false);
  const [icone, setIcone] = useState("");
  const [comando, setComando] = useState("");
  const [editando, setEditando] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [icones, setIcones] = useState<string[]>([]);
  const [info, setInfo] = useState<string | null>(null);

  useEffect(() => {
    if (!pastaBase.trim()) return;
    listarIcones(pastaBase).then((lista) => {
      if (lista) setIcones(lista);
    });
  }, [pastaBase]);

  const categoriaAtiva =
    CATEGORIAS.find((c) => c.id === categoria) ?? CATEGORIAS[0];

  function limparFormulario() {
    setTitulo("");
    setCaminho("");
    setCategoria("musica");
    setCodigo("");
    setCodigoEditado(false);
    setIcone("");
    setComando("");
    setEditando(null);
    setErro(null);
  }

  function guardar() {
    setErro(null);
    setInfo(null);
    if (!titulo.trim() || !caminho.trim()) {
      setErro("Preencha o título e o caminho da pasta.");
      return;
    }
    const codigoFinal = (codigoEditado ? codigo : sugerirCodigo(titulo))
      .trim()
      .toUpperCase();
    const problema = validarCodigo(codigoFinal, pastas, editando ?? undefined);
    if (problema) {
      setErro(problema);
      return;
    }
    const pasta: PastaRegistada = {
      codigo: codigoFinal,
      nome: titulo.trim(),
      caminho: caminho.trim(),
      tipo: categoria,
      icone: icone || null,
      comando: categoria === "comando" ? comando.trim() || null : null,
    };
    if (editando) {
      aoMudarPastas(pastas.map((p) => (p.codigo === editando ? pasta : p)));
      setInfo(`Pasta ${codigoFinal} atualizada.`);
    } else {
      aoMudarPastas([...pastas, pasta]);
      setInfo(`Pasta ${codigoFinal} registada. Já pode criar o atalho no Spaces.`);
    }
    limparFormulario();
  }

  function comecarEdicao(pasta: PastaRegistada) {
    setTitulo(pasta.nome);
    setCaminho(pasta.caminho);
    setCategoria(pasta.tipo);
    setCodigo(pasta.codigo);
    setCodigoEditado(true);
    setIcone(pasta.icone ?? "");
    setComando(pasta.comando ?? "");
    setEditando(pasta.codigo);
    setErro(null);
    setInfo(null);
  }

  function remover(pasta: PastaRegistada) {
    if (
      !window.confirm(
        `Remover o cadastro da pasta "${pasta.nome}" (${pasta.codigo})?\n\nIsto só remove o cadastro — os ficheiros no disco ficam intactos.`,
      )
    ) {
      return;
    }
    aoMudarPastas(pastas.filter((p) => p.codigo !== pasta.codigo));
    setInfo(`Cadastro de ${pasta.codigo} removido. Os ficheiros no disco não foram apagados.`);
  }

  return (
    <section className="painel" aria-label="Gestor de pastas">
      <h2>Gestor — pastas de trabalho</h2>

      <label className="gestor-admin">
        <input
          type="checkbox"
          checked={admin}
          onChange={(e) => aoMudarAdmin(e.target.checked)}
        />
        Estou a operar como administrador
      </label>
      {!admin && (
        <p className="aviso" style={{ marginTop: 8 }}>
          Só operadores com papel de administrador criam, editam ou removem
          pastas. O login de operadores ainda não está ligado à UI — por
          agora, marque a caixa acima para ativar o modo de administrador
          (o login passa a controlar isto quando existir).
        </p>
      )}

      <fieldset disabled={!admin} className="gestor-form">
        <div className="gestor-linha">
          <label>
            Título
            <input
              value={titulo}
              onChange={(e) => {
                setTitulo(e.target.value);
                if (!codigoEditado) setCodigo(sugerirCodigo(e.target.value));
              }}
              placeholder="Ex.: Vinhetas de Verão"
            />
          </label>
          <label>
            Código (campo “Registrar”)
            <input
              value={codigo}
              onChange={(e) => {
                setCodigo(e.target.value.toUpperCase());
                setCodigoEditado(true);
              }}
              placeholder="Sugerido a partir do título"
            />
          </label>
        </div>
        <label>
          Diretório da pasta
          <input
            value={caminho}
            onChange={(e) => setCaminho(e.target.value)}
            placeholder="Ex.: C:\Radio\Vinhetas\Verao  ou  ~/Radio/Vinhetas/Verao"
          />
        </label>
        <div className="gestor-linha">
          <label>
            Categoria
            <select value={categoria} onChange={(e) => setCategoria(e.target.value)}>
              {CATEGORIAS.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.rotulo}
                </option>
              ))}
            </select>
          </label>
          <label>
            Ícone
            <select value={icone} onChange={(e) => setIcone(e.target.value)}>
              <option value="">(sem ícone)</option>
              {icones.map((nome) => (
                <option key={nome} value={nome}>
                  {nome}
                </option>
              ))}
            </select>
          </label>
        </div>
        <p className="gestor-dica">{categoriaAtiva.comportamento}</p>
        {categoria === "comando" && (
          <label>
            Linha de comando
            <input
              value={comando}
              onChange={(e) => setComando(e.target.value)}
              placeholder="Ex.: SAT ON"
            />
          </label>
        )}
        {icones.length === 0 && (
          <p className="gestor-dica">
            Sem pasta de ícones: crie uma pasta <code>Icones</code> dentro da
            pasta base da rádio ({pastaBase.trim() || "defina a pasta base no Make It! ou ao carregar o mapa"})
            e coloque lá os ficheiros de imagem (.png, .ico, .svg).
          </p>
        )}
        {erro && <p className="aviso">{erro}</p>}
        {info && (
          <p className="aviso" role="status" style={{ background: "color-mix(in srgb, var(--verde) 12%, transparent)", borderColor: "var(--verde)" }}>
            {info}
          </p>
        )}
        <div className="acoes">
          <button type="button" className="botao botao-primario" onClick={guardar}>
            {editando ? "Guardar alterações" : "Registar pasta"}
          </button>
          {editando && (
            <button type="button" className="botao" onClick={limparFormulario}>
              Cancelar edição
            </button>
          )}
        </div>
      </fieldset>

      <ul className="lista" style={{ marginTop: 12 }}>
        {pastas.map((pasta) => (
          <li key={pasta.codigo} className="pasta-item">
            <span>
              <b>{pasta.nome}</b>{" "}
              <small>
                ({pasta.codigo} · {CATEGORIAS.find((c) => c.id === pasta.tipo)?.rotulo ?? pasta.tipo}
                {pasta.icone ? ` · ícone ${pasta.icone}` : ""})
              </small>
              <br />
              <code>{pasta.caminho}</code>
            </span>
            <span className="gestor-acoes">
              <button
                type="button"
                className="botao-mini"
                title="Criar atalho no Spaces — aparece logo no painel Spaces, sem reiniciar"
                onClick={() => aoCriarAtalhoSpaces(pasta)}
              >
                <Icone nome="arrow-right" /> Spaces
              </button>
              <button
                type="button"
                className="botao-mini"
                disabled={!admin}
                onClick={() => comecarEdicao(pasta)}
              >
                Editar
              </button>
              <button
                type="button"
                className="botao-mini"
                disabled={!admin}
                title="Remove só o cadastro — os ficheiros no disco ficam intactos"
                onClick={() => remover(pasta)}
              >
                Remover
              </button>
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
