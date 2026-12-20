; Hooks del instalador NSIS de Hialo (bundle.windows.nsis.installerHooks en tauri.conf.json).
;
; Windows guarda el icono de cada programa en su caché indexado por la ruta del archivo. Al
; actualizar, hialo.exe se reemplaza en la misma ruta y Windows seguiría mostrando el icono anterior
; en la barra de tareas, el menú Inicio y los accesos directos. Al terminar se le avisa de que los
; iconos cambiaron para que los vuelva a leer.

!macro HIALO_REFRESCAR_ICONOS
  ; SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, ruta): este archivo cambió.
  System::Call 'shell32::SHChangeNotify(i 0x00002000, i 0x0005, w "$INSTDIR\${MAINBINARYNAME}.exe", p 0)'
  ; SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST): vaciar la caché de iconos del Explorador.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ; Lo mismo que hace Windows al instalar un tema: rehace la caché de iconos del usuario.
  IfFileExists "$SYSDIR\ie4uinit.exe" 0 +2
    ExecWait '"$SYSDIR\ie4uinit.exe" -show'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro HIALO_REFRESCAR_ICONOS
!macroend
