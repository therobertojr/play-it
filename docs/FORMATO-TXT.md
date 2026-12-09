# Formato do mapa / grade em `.txt` — Play It!

> **Este documento é só um apontador.** A gramática completa do
> `.txt` (mapa comercial e grade musical) vive num único lugar, a
> cópia canônica no repositório `radio-core`:
>
> <https://github.com/therobertojr/radio-core/blob/main/docs/FORMATO-TXT.md>
>
> (No disco: `../radio-core/docs/FORMATO-TXT.md`.)
>
> Não existe uma segunda cópia da gramática neste repositório — para
> a gramática não divergir entre programas. Qualquer mudança de
> gramática atualiza a cópia canônica no mesmo commit que o código,
> com os testes do parser.

## Resumo (não substitui a cópia canônica)

- Um ficheiro `.txt` por dia, na pasta `Mapas/` (comerciais) e
  `Grades/` (musical). O operador monta-o no Bloco de Notas se
  quiser; o Make It! é só um editor mais confortável do mesmo
  ficheiro. O Play It! lê o `.txt` puro.
- Formato: `HH:MM <item>[, <item> ...]` — ex.:
  `06:00 VH, 55, 23, VH, 62, 12, VH, 42, VHC, HC`.
- Códigos reservados: `VH` (vinheta de hora), `VHC` (vinheta de hora
  certa), `HC` (hora certa — voz `HH`+`MM`); códigos numéricos são
  comerciais (a pasta registada resolve código → ficheiro);
  `MUS:<código>`, `TRILHA:<código>`, `TEXTO:<código>`.
- Códigos personalizáveis (ex.: `VHTV`, `VHTVP1`): criam-se primeiro
  na tela **Cadastro de Códigos** do Make It! (ou à mão no
  `codigos.json`) e só depois se usam no mapa.
- `TEMP` (temperatura) foi **descontinuado em 08/12/2026**: a emissora
  não usa leitura de temperatura. O código continua reservado — não
  pode ser recriado com outro significado — e mapas com `TEMP` dão um
  aviso de validação, sem quebrar o resto do mapa.
- Código desconhecido → aviso de validação, item marcado, sem quebrar
  o resto do mapa. Ficheiro em falta no horário → o Play It! salta o
  item e regista no log.

## No Play It!

O mapa do dia carrega-se com o botão **“Carregar mapa”** da barra de
ferramentas (ver `docs/EXECUCAO.md` §6). Confirme o ficheiro
carregado antes de ir ao ar — a escolha do mapa do dia pela data
ainda está em curso (Fase 0 do plano de execução, achado AU-C1).
