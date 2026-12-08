; automacao-radio.nsi — Instalador unificado da suíte de automação de rádio.
;
; Instala de uma só vez os 3 programas da suíte (Play It!, Make It! e
; Record It!), a partir dos .msi gerados pelo Tauri no CI. Cada programa
; continua a ter o seu instalador individual (.msi/.deb); este instalador
; é só a forma cómoda de instalar os 3 juntos num computador novo
; (ex.: o PC de um colega da emissora).
;
; Como é gerado (ver .github/workflows/release.yml):
;   1. cada app publica o seu .msi na sua própria Release (tag vX.Y.Z);
;   2. o workflow de release descarrega os 3 .msi para ESTA pasta;
;   3. `makensis /DVERSION=<versão> automacao-radio.nsi`
;      (o /DVERSION substitui o valor por omissão abaixo).
; Validação local: precisa do NSIS instalado (`makensis`); neste VM não
; há NSIS, por isso a validação da sintaxe corre no CI (job Windows do
; workflow de release).
;
; Notas de desenho:
;   - Cada .msi é instalado em modo passivo (`/passive`): o colega vê a
;     barra de progresso mas não precisa de responder a nada.
;   - A pasta escolhida nesta janela aplica-se aos 3 programas
;     (`INSTALLDIR` do .msi); se um .msi ignorar a propriedade, instala
;     na sua pasta por omissão e o script procura o executável nos dois
;     sítios antes de criar os atalhos.
;   - O instalador NÃO é assinado por certificado de código: no Windows
;     vai aparecer o aviso do SmartScreen ("editor desconhecido"). É
;     esperado; ver instalador/README.md.
;   - A desinstalação corre o desinstalador silencioso de cada .msi
;     (lido do registo do Windows) e remove os atalhos e este instalador.

!ifndef VERSION
  !define VERSION "0.1.0"
!endif

!define SUITE_NOME "Automação de Rádio"
!define SUITE_PUBLISHER "Roberto Oliveira de Lima Junior"

; O nome da suíte e os textos têm acentos: o instalador é Unicode para
; que "Automação de Rádio" não fique com caracteres trocados no registo
; nem nas pastas/atalhos.
Unicode True
!define MSI_PLAYIT "Play It!_${VERSION}_x64_en-US.msi"
!define MSI_MAKEIT "Make It!_${VERSION}_x64_en-US.msi"
!define MSI_RECORDIT "Record It!_${VERSION}_x64_en-US.msi"

Name "${SUITE_NOME} ${VERSION}"
OutFile "AutomacaoRadio-${VERSION}-Windows-x64.exe"
InstallDir "$PROGRAMFILES64\${SUITE_NOME}"
InstallDirRegKey HKLM "Software\${SUITE_NOME}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
Icon "..\..\src-tauri\icons\icon.ico"
UninstallIcon "..\..\src-tauri\icons\icon.ico"
BrandingText "${SUITE_NOME} ${VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Este instalador é só para Windows de 64 bits."
    Abort
  ${EndIf}
FunctionEnd

; Instala um programa da suíte e cria os seus atalhos.
; Parâmetros da macro: nome de apresentação, nome do .msi, nome do .exe.
!macro INSTALAR_APP DISPLAY MSI EXE
  DetailPrint "A instalar ${DISPLAY}..."
  ExecWait 'msiexec /i "$TEMP\AutomacaoRadio-Setup\${MSI}" /passive INSTALLDIR="$INSTDIR\${DISPLAY}" REBOOT=ReallySuppress' $0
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
    CreateShortCut "$DESKTOP\${DISPLAY}.lnk" "$1"
  ${EndIf}
!macroend

Section "Suíte completa"
  SectionIn RO
  SetOutPath "$TEMP\AutomacaoRadio-Setup"
  File "${MSI_PLAYIT}"
  File "${MSI_MAKEIT}"
  File "${MSI_RECORDIT}"

  !insertmacro INSTALAR_APP "Play It!" "${MSI_PLAYIT}" "play-it.exe"
  !insertmacro INSTALAR_APP "Make It!" "${MSI_MAKEIT}" "make-it.exe"
  !insertmacro INSTALAR_APP "Record It!" "${MSI_RECORDIT}" "record-it.exe"

  ; Atalho de desinstalação no Menu Iniciar.
  CreateShortCut "$SMPROGRAMS\${SUITE_NOME}\Desinstalar ${SUITE_NOME}.lnk" "$INSTDIR\desinstalar.exe"

  WriteUninstaller "$INSTDIR\desinstalar.exe"
  WriteRegStr HKLM "Software\${SUITE_NOME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio" "DisplayName" "${SUITE_NOME} (Play It!, Make It!, Record It!)"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio" "Publisher" "${SUITE_PUBLISHER}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio" "UninstallString" "$INSTDIR\desinstalar.exe"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio" "NoRepair" 1

  ; Limpar os .msi temporários.
  RMDir /r "$TEMP\AutomacaoRadio-Setup"
SectionEnd

; Corre o desinstalador silencioso de um programa, procurado no registo
; do Windows pelo nome apresentado (DisplayName). Recebe o nome na pilha.
Function DesinstalarApp
  Exch $R0
  Push $R1
  Push $R2
  Push $R3
  Push $R4
  SetRegView 64
  StrCpy $R1 0
  loop:
    EnumRegKey $R2 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R1
    StrCmp $R2 "" fim
    ReadRegStr $R3 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R2" "DisplayName"
    StrCmp $R3 $R0 0 proximo
    ReadRegStr $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R2" "QuietUninstallString"
    StrCmp $R4 "" proximo
    DetailPrint "A remover $R0..."
    ExecWait "$R4"
    Goto fim
  proximo:
    IntOp $R1 $R1 + 1
    Goto loop
  fim:
    Pop $R4
    Pop $R3
    Pop $R2
    Pop $R1
    Pop $R0
FunctionEnd

Section "Uninstall"
  Push "Play It!"
  Call DesinstalarApp
  Push "Make It!"
  Call DesinstalarApp
  Push "Record It!"
  Call DesinstalarApp

  Delete "$SMPROGRAMS\${SUITE_NOME}\Play It!.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Make It!.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Record It!.lnk"
  Delete "$SMPROGRAMS\${SUITE_NOME}\Desinstalar ${SUITE_NOME}.lnk"
  RMDir "$SMPROGRAMS\${SUITE_NOME}"
  Delete "$DESKTOP\Play It!.lnk"
  Delete "$DESKTOP\Make It!.lnk"
  Delete "$DESKTOP\Record It!.lnk"

  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\AutomacaoRadio"
  DeleteRegKey HKLM "Software\${SUITE_NOME}"
SectionEnd
