; automacao-radio.nsi — Instalador unificado Hitmo Audio Suite.
;
; Instala de uma só vez os programas da suíte de automação de rádio
; (Play It!, Make It! e Record It!), a partir dos .msi gerados pelo
; Tauri no CI. O Play It! é obrigatório; o Make It! e o Record It!
; são componentes opcionais (pré-selecionados) na página de
; componentes. Cada programa continua a ter o seu instalador
; individual (.msi/.deb); este instalador é só a forma cómoda de
; instalar a suíte junta num computador novo (ex.: o PC de um colega
; da emissora).
;
; Como é gerado (ver .github/workflows/release.yml):
;   1. cada app publica o seu .msi na sua própria Release (tag vX.Y.Z);
;   2. o workflow de release descarrega os 3 .msi para ESTA pasta;
;   3. `makensis /DAPPVERSION=<versão da app> /DTAGVERSION=<versão da tag> automacao-radio.nsi`
;      (os /D… substituem os valores por omissão abaixo).
;
; Duas versões: APPVERSION é a versão da app instalada (`0.2.0`) —
; nomes dos .msi e DisplayVersion; TAGVERSION é a versão da tag
; (`0.2.0-beta.1`) — nome do .exe e título do instalador. A versão da
; app é a tag sem o sufixo pré-release (o MSI/WiX rejeita pré-release
; não numérico); ver .github/workflows/release.yml.
; Validação local: precisa do NSIS instalado (`makensis`); neste VM não
; há NSIS, por isso a validação da sintaxe corre no CI (job Windows do
; workflow de release).
;
; Notas de desenho:
;   - Cada .msi é instalado em modo passivo (`/passive`): o colega vê a
;     barra de progresso mas não precisa de responder a nada.
;   - A pasta escolhida nesta janela aplica-se aos programas
;     escolhidos (`INSTALLDIR` do .msi); se um .msi ignorar a
;     propriedade, instala na sua pasta por omissão e o script
;     procura o executável nos dois sítios antes de criar os atalhos.
;   - O instalador NÃO é assinado por certificado de código: no Windows
;     vai aparecer o aviso do SmartScreen ("editor desconhecido"). É
;     esperado; ver instalador/README.md.
;   - A desinstalação corre o desinstalador silencioso de cada .msi
;     instalado (lido do registo do Windows) e remove os atalhos e
;     este instalador. Uma instalação parcial desinstala limpo: só o
;     que foi instalado é removido (o resto é avisado, não falha).
;     Antes disso, corre `play-it --uninstall` para remover o verbo
;     "Registrar no Play It!" do menu de contexto (AU-M2), que o .msi
;     não remove. Depois de instalar o Play It!, corre
;     `play-it --install` para registar esse verbo (AU-M3).
;   - O aviso de licenças de terceiros (THIRD-PARTY-LICENSES.md, AU-M34)
;     é copiado para a pasta da suíte, com atalho no Menu Iniciar, e é
;     mostrado durante a instalação (MUI_PAGE_LICENSE, NF-B2).
;   - D2-N2 (2.ª ronda): o instalador BLOQUEIA quando encontra uma
;     instalação individual anterior (v0.1.0) — ver `.onInit` — e o
;     desinstalador remove TODAS as entradas com o mesmo prefixo
;     (antes, parava na primeira e deixava a outra órfã sem aviso).

!ifndef APPVERSION
  !define APPVERSION "0.2.0"
!endif
!ifndef TAGVERSION
  !define TAGVERSION "0.2.0-beta.1"
!endif

!define SUITE_NOME "Hitmo Audio Suite"
!define SUITE_PUBLISHER "Roberto Oliveira de Lima Junior"

; D2-N2: instalações individuais anteriores encontradas pelo
; `.onInit` (um DisplayName por linha, para a mensagem de bloqueio).
Var InstalacoesAntigas

; Os textos do instalador têm acentos: o instalador é Unicode para
; que nada fique com caracteres trocados no registo nem nas
; pastas/atalhos.
Unicode True
!define MSI_PLAYIT "Play It!_${APPVERSION}_x64_pt-BR.msi"
!define MSI_MAKEIT "Make It!_${APPVERSION}_x64_pt-BR.msi"
!define MSI_RECORDIT "Record It!_${APPVERSION}_x64_pt-BR.msi"

Name "${SUITE_NOME} ${TAGVERSION}"
OutFile "HitmoAudioSuite-${TAGVERSION}-Windows-x64.exe"
InstallDir "$PROGRAMFILES64\${SUITE_NOME}"
InstallDirRegKey HKLM "Software\${SUITE_NOME}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
Icon "..\..\src-tauri\icons\icon.ico"
UninstallIcon "..\..\src-tauri\icons\icon.ico"
BrandingText "${SUITE_NOME} ${TAGVERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!insertmacro MUI_PAGE_WELCOME
; NF-B2: o instalador mostra a licença durante a instalação. O arquivo
; é o THIRD-PARTY-LICENSES.md do Play It! (licença MIT da suíte +
; licenças dos componentes embutidos, ex.: ffmpeg GPLv3); o instalador
; também o copia para a pasta da suíte (ver a Section, abaixo).
!insertmacro MUI_PAGE_LICENSE "..\..\THIRD-PARTY-LICENSES.md"
; Página de componentes: Play It! obrigatório, Make It! e Record It!
; opcionais (pré-selecionados) — ver as secções abaixo.
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

; Procura uma instalação individual anterior pelo prefixo do
; DisplayName (recebido na pilha, ex.: "Play It!") e, se encontrar,
; acrescenta cada DisplayName a `$InstalacoesAntigas` (um por linha).
; Não devolve nada na pilha. A comparação é por PREFIXO, como em
; `un.DesinstalarApp` (o instalador pode acrescentar a versão ao
; nome, ex.: "Play It! 0.1.0").
Function ProcurarInstalacaoAntiga
  Exch $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  SetRegView 64
  StrLen $R5 $R0
  StrCpy $R1 0
  loop_antiga:
    EnumRegKey $R2 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R1
    StrCmp $R2 "" fim_antiga
    ReadRegStr $R3 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R2" "DisplayName"
    StrCpy $R4 $R3 $R5
    StrCmp $R4 $R0 0 seguinte_antiga
    StrCmp $InstalacoesAntigas "" primeira_antiga
    StrCpy $InstalacoesAntigas "$InstalacoesAntigas$\r$\n$R3"
    Goto seguinte_antiga
  primeira_antiga:
    StrCpy $InstalacoesAntigas $R3
  seguinte_antiga:
    IntOp $R1 $R1 + 1
    Goto loop_antiga
  fim_antiga:
    Pop $R5
    Pop $R4
    Pop $R3
    Pop $R2
    Pop $R1
    Pop $R0
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Este instalador é só para Windows de 64 bits."
    Abort
  ${EndIf}
  ; D2-N6 (3.ª ronda): o instalador NSIS é um processo 32-bit em
  ; WOW64, por isso a vista do registo por omissão é a de 32-bit —
  ; mas a chave da suíte vive na vista de 64-bit (a Section -Post
  ; escreve-a com `SetRegView 64`, ver abaixo). Sem isto, o guarda
  ; lê a vista de 32-bit, não encontra a chave e a detecção corre
  ; na vista de 64-bit, onde encontra a entrada "Play It!" do
  ; próprio .msi da suíte e bloqueia a reinstalação com "Já existe
  ; uma instalação individual anterior". A vista repõe-se em
  ; `Default` no fim desta função.
  SetRegView 64
  ; D2-N2 (2.ª ronda): a v0.1.0 instalava cada programa pelo seu .msi
  ; individual. Sem esta verificação, instalar a suíte por cima deixa
  ; duas entradas "Play It!" (a v0.1.0 e a da suíte) a lutar pelo verbo
  ; "Registrar no Play It!" no menu de contexto. Por isso o instalador
  ; BLOQUEIA quando encontra uma instalação individual anterior e diz
  ; para a desinstalar primeiro (Definições > Aplicações) antes de
  ; voltar a correr este instalador.
  ; A detecção é pela chave de desinstalação (DisplayName); a pasta
  ; NÃO chega como sinal — depois de instalar a suíte, a pasta
  ; "$PROGRAMFILES64\Play It!" também pode existir (o .msi pode
  ; ignorar o INSTALLDIR), por isso bloquear pela pasta impediria
  ; reinstalar a própria suíte. E quando a suíte já está instalada,
  ; isto é uma reinstalação — não se bloqueia (as entradas "Play It!"
  ; nesse caso são as dos .msi da própria suíte).
  ReadRegStr $0 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "DisplayName"
  ${If} $0 == ""
    StrCpy $InstalacoesAntigas ""
    Push "Play It!"
    Call ProcurarInstalacaoAntiga
    Push "Make It!"
    Call ProcurarInstalacaoAntiga
    Push "Record It!"
    Call ProcurarInstalacaoAntiga
    ${If} $InstalacoesAntigas != ""
      MessageBox MB_OK|MB_ICONSTOP "Já existe uma instalação individual anterior dos programas da suíte neste computador. Desinstale-a primeiro em Definições > Aplicações e volte a correr este instalador — instalar a suíte por cima deixaria duas entradas iguais a lutar pelo menu de contexto 'Registrar no Play It!'.$\r$\n$\r$\nEncontrado: $InstalacoesAntigas"
      Abort
    ${EndIf}
  ${EndIf}
  ; D2-N6: repor a vista por omissão — a Section -Post volta a pôr
  ; `SetRegView 64` antes de escrever a chave da suíte (ver lá).
  SetRegView Default
FunctionEnd

; Instala um programa da suíte e cria os seus atalhos.
; Parâmetros da macro: nome de apresentação, nome do .msi, nome do .exe.
!macro INSTALAR_APP DISPLAY MSI EXE
  DetailPrint "A instalar ${DISPLAY}..."
  ExecWait 'msiexec /i "$TEMP\HitmoAudioSuite-Setup\${MSI}" /passive INSTALLDIR="$INSTDIR\${DISPLAY}" REBOOT=ReallySuppress' $0
  ${If} $0 != 0
    DetailPrint "AVISO: a instalação de ${DISPLAY} devolveu o código $0."
  ${EndIf}
  ; Localizar o executável: pasta escolhida aqui ou pasta por omissão do .msi.
  ${If} ${FileExists} "$INSTDIR\${DISPLAY}\${EXE}"
    StrCpy $1 "$INSTDIR\${DISPLAY}\${EXE}"
  ${ElseIf} ${FileExists} "$PROGRAMFILES64\${DISPLAY}\${EXE}"
    StrCpy $1 "$PROGRAMFILES64\${DISPLAY}\${EXE}"
  ${Else}
    StrCpy $1 ""
    DetailPrint "AVISO: não foi encontrado ${EXE} depois de instalar ${DISPLAY}."
  ${EndIf}
  ${If} $1 != ""
    CreateDirectory "$SMPROGRAMS\${SUITE_NOME}"
    CreateShortCut "$SMPROGRAMS\${SUITE_NOME}\${DISPLAY}.lnk" "$1"
  ${EndIf}
!macroend

; Componentes da suíte (página de componentes do instalador):
; o Play It! é obrigatório (SectionIn RO — não se pode desmarcar);
; o Make It! e o Record It! são opcionais e vêm pré-selecionados.
; Cada secção instala só o seu .msi e cria só os seus atalhos; a
; secção -Post (sempre executada, oculta) faz a finalização comum
; (licenças, atalho de desinstalação, registo) e limpa os .msi
; temporários — por isso vive no fim, depois de todas as secções.

Section "Play It!" SecPlayIt
  SectionIn RO
  SetOutPath "$TEMP\HitmoAudioSuite-Setup"
  File "${MSI_PLAYIT}"

  !insertmacro INSTALAR_APP "Play It!" "${MSI_PLAYIT}" "play-it.exe"

  ; Registar o verbo "Registrar no Play It!" no menu de contexto (AU-M3).
  ; Tem de correr já aqui: o $1 vem da macro acima (caminho do
  ; play-it.exe) e é reescrito por cada chamada seguinte da macro.
  ${If} $1 != ""
    DetailPrint "A registar o menu de contexto 'Registrar no Play It!'..."
    ExecWait '"$1" --install' $0
    ${If} $0 != 0
      DetailPrint "AVISO: o registo do menu de contexto devolveu o código $0; o menu pode ser registado à mão com 'play-it --install'."
    ${EndIf}
  ${EndIf}
SectionEnd

Section "Make It!" SecMakeIt
  SetOutPath "$TEMP\HitmoAudioSuite-Setup"
  File "${MSI_MAKEIT}"

  !insertmacro INSTALAR_APP "Make It!" "${MSI_MAKEIT}" "make-it.exe"
SectionEnd

Section "Record It!" SecRecordIt
  SetOutPath "$TEMP\HitmoAudioSuite-Setup"
  File "${MSI_RECORDIT}"

  !insertmacro INSTALAR_APP "Record It!" "${MSI_RECORDIT}" "record-it.exe"
SectionEnd

Section -Post
  ; Aviso de licenças de terceiros (AU-M34): acompanha a suíte instalada.
  SetOutPath "$INSTDIR"
  File "..\..\THIRD-PARTY-LICENSES.md"
  CreateShortCut "$SMPROGRAMS\${SUITE_NOME}\Licenças de terceiros.lnk" "$INSTDIR\THIRD-PARTY-LICENSES.md"

  ; Atalho de desinstalação no Menu Iniciar.
  CreateShortCut "$SMPROGRAMS\${SUITE_NOME}\Desinstalar ${SUITE_NOME}.lnk" "$INSTDIR\desinstalar.exe"

  WriteUninstaller "$INSTDIR\desinstalar.exe"
  ; D2-N6 (3.ª ronda): a chave da suíte tem de ficar na vista de
  ; 64-bit — é lá que o guarda do `.onInit` a procura. Antes, isto
  ; dependia de a vista 64 persistir da `ProcurarInstalacaoAntiga`
  ; (o `.onInit` agora repõe `Default` no fim); pôr a vista aqui
  ; torna a escrita explícita e independente dessa persistência.
  ; Sem isto, a chave caía na vista de 32-bit e a corrida seguinte
  ; voltava a bloquear (a 3.ª corrida, não a 2.ª).
  SetRegView 64
  WriteRegStr HKLM "Software\${SUITE_NOME}" "InstallDir" "$INSTDIR"
  ; O DisplayName é só o nome da suíte (sem a lista de programas):
  ; numa instalação parcial, a lista estaria errada.
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "DisplayName" "${SUITE_NOME}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "DisplayVersion" "${APPVERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "Publisher" "${SUITE_PUBLISHER}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "UninstallString" "$INSTDIR\desinstalar.exe"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite" "NoRepair" 1
  ; D2-N6: repor a vista por omissão depois das escritas da suíte.
  SetRegView Default

  ; Limpar os .msi temporários.
  RMDir /r "$TEMP\HitmoAudioSuite-Setup"
SectionEnd

; Descrições dos componentes na página de componentes.
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPlayIt} "O programa de playout/automação 24/7 — o coração da suíte. Obrigatório."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMakeIt} "Editor da grade musical e do mapa comercial (opcional)."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecRecordIt} "Gravação de censura/auditoria e relatórios (opcional)."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Corre o desinstalador silencioso de um programa, procurado no registo
; do Windows pelo nome apresentado (DisplayName). Recebe o nome na pilha.
; A comparação é por PREFIXO (ex.: "Play It!" casa com "Play It!" e com
; "Play It! 0.1.0"), porque o instalador pode acrescentar a versão ao
; nome. Usa QuietUninstallString e, se não existir, UninstallString com
; /quiet /norestart. Se não encontrar nada, avisa em vez de falhar em
; silêncio (AU-A8, 1.10).
; D2-N2 (2.ª ronda): trata TODOS os resultados do prefixo — antes,
; parava no PRIMEIRO (com a v0.1.0 e a suíte instaladas, desinstalar a
; suíte removia só uma e deixava a outra órfã sem aviso). Cada passagem
; remove o primeiro resultado e recomeça a enumeração do início:
; remover uma chave faz deslizar os índices, e recomeçar evita saltar
; entradas. O contador de passagens evita um ciclo infinito se um
; desinstalador falhar sem remover a chave (nesse caso avisa o que
; ficou por remover). No fim, diz quantos programas removeu.
; Só é chamada na secção de desinstalação, por isso o nome tem o
; prefixo "un." exigido pelo NSIS (sem ele o makensis aborta com
; "Call must be used with function names starting with un.").
Function un.DesinstalarApp
  Exch $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  Push $R5
  Push $R6
  Push $R7
  Push $R8
  Push $R9
  SetRegView 64
  StrLen $R6 $R0
  StrCpy $R8 0
  StrCpy $R9 0
  repetir:
    IntOp $R9 $R9 + 1
    ${If} $R9 > 10
      DetailPrint "AVISO: depois de 10 tentativas, ainda há programas com o nome a começar por '$R0' por remover; desinstale-os à mão em Definições > Aplicações."
      Goto fim
    ${EndIf}
    StrCpy $R1 0
  loop:
    EnumRegKey $R2 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R1
    StrCmp $R2 "" sem_mais
    ReadRegStr $R3 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R2" "DisplayName"
    StrCpy $R5 $R3 $R6
    StrCmp $R5 $R0 0 proximo
    ; DisplayName começa pelo nome procurado: tentar o desinstalador
    ; silencioso, com fallback para o normal em modo silencioso.
    ReadRegStr $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R2" "QuietUninstallString"
    StrCmp $R4 "" sem_quiet
    DetailPrint "A remover $R3 (desinstalador silencioso)..."
    ExecWait "$R4" $R7
    IntOp $R8 $R8 + 1
    Goto repetir
  sem_quiet:
    ReadRegStr $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R2" "UninstallString"
    StrCmp $R4 "" proximo
    DetailPrint "A remover $R3 (sem QuietUninstallString; a usar UninstallString)..."
    ExecWait '$R4 /quiet /norestart' $R7
    IntOp $R8 $R8 + 1
    Goto repetir
  proximo:
    IntOp $R1 $R1 + 1
    Goto loop
  sem_mais:
    ${If} $R8 == 0
      DetailPrint "AVISO: não foi encontrado nenhum programa instalado com o nome a começar por '$R0'; a desinstalação desse programa fica por fazer."
    ${Else}
      DetailPrint "Removido(s) $R8 programa(s) com o nome a começar por '$R0'."
    ${EndIf}
  fim:
    Pop $R9
    Pop $R8
    Pop $R7
    Pop $R6
    Pop $R5
    Pop $R4
    Pop $R3
    Pop $R2
    Pop $R1
    Pop $R0
FunctionEnd

Section "Uninstall"
  ; Remover primeiro o verbo "Registrar no Play It!" do menu de contexto
  ; (AU-M2): o desinstalador de cada .msi não o remove. Os dados do
  ; operador (%APPDATA%) ficam de propósito — apagar à mão se quiser.
  ${If} ${FileExists} "$INSTDIR\Play It!\play-it.exe"
    ExecWait '"$INSTDIR\Play It!\play-it.exe" --uninstall'
  ${ElseIf} ${FileExists} "$PROGRAMFILES64\Play It!\play-it.exe"
    ExecWait '"$PROGRAMFILES64\Play It!\play-it.exe" --uninstall'
  ${EndIf}

  Push "Play It!"
  Call un.DesinstalarApp
  Push "Make It!"
  Call un.DesinstalarApp
  Push "Record It!"
  Call un.DesinstalarApp

  Delete "$SMPROGRAMS\${SUITE_NOME}\Play It!.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Make It!.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Record It!.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Licenças de terceiros.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Desinstalar ${SUITE_NOME}.lnk"
  RMDir "$SMPROGRAMS\${SUITE_NOME}"

  Delete "$INSTDIR\THIRD-PARTY-LICENSES.md"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\HitmoAudioSuite"
  DeleteRegKey HKLM "Software\${SUITE_NOME}"
SectionEnd
