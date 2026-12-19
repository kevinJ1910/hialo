import { abrirBoveda, bovedasConocidas, crearBoveda } from './componentes/Boveda';
import { abrirHistorialCarpeta, refrescarVersionadas } from './componentes/Versiones';
import { abrirSincronizacion } from './componentes/Sincronizar';
import { abrirEnEditor, abrirLimpieza } from './componentes/Desarrollo';
import { alternarTerminal, iniciarTerminal } from './componentes/Terminal';
// Punto de entrada: monta la ventana, la disposición de paneles y los atajos de teclado.
import './estilos.css';
import { api, escuchar, nativo } from './api';
import { crearCapasArrastre, iniciarArrastreExterno, pestanaAVentana } from './arrastre';
import { iniciarAjustes, iniciarHerramientas } from './ajustes';
import { dividir, guardar, iniciar, paneles, pintar, quitar, restaurar } from './disposicion';
import { activar, bus, estado, fijar } from './estado';
import { cerrarFiltros } from './filtros';
import { iniciarTareas } from './componentes/Tareas';
import { abrirPaleta, iniciarPaleta, type Accion } from './componentes/Paleta';
import { guardarAjustes } from './estado';
import { deshacer, refrescarHistorial, rehacer } from './historial';
import { iniciarLateral, marcarActivo } from './lateral';
import { Panel } from './panel';
import { abrirMapaUso, cerrarMapaUso, iniciarMapaUso, mapaAbierto, subirMapa } from './componentes/MapaUso';
import { cerrarRapida, iniciarPrevia, moverRapida, pintarPrevia, rapidaAbierta, vistaRapida } from './previa';
import { cerrarMenu, aviso } from './ui';
import { modalAbierto } from './componentes/Dialogo';
import { abrirDuplicados } from './componentes/Duplicados';
import { buscarActualizaciones, iniciarActualizaciones } from './componentes/Actualizar';
import { iniciarRaton } from './raton';
import { abrirPropiedades, copiarRutas } from './shell';
import { abrirEspacio, abrirEtiquetar, crearMarca, guardarEspacio, iniciarOrganizar } from './componentes/Organizar';
import { abrirReglas } from './componentes/Reglas';
import { abrirRenombrado } from './componentes/Renombrar';
import { abrirAtajos } from './componentes/Atajos';
import { abrirPlugins, refrescarPlugins } from './componentes/Plugins';
import { abrirAjustesIa, organizarIa, preguntarIa, refrescarIa } from './componentes/IA';
import { org } from './org';
import { $, debounce } from './util';
import { alCambiarVim, atajoDe, comandoDe, registrarComandos, teclaVim, type AccionesVim, type Comando } from './atajos';

async function controlesVentana(): Promise<void> {
  if (!nativo) {
    $('.controles').classList.add('oculto');
    return;
  }
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const w = getCurrentWindow();
  $('#b-min').onclick = () => void w.minimize();
  $('#b-max').onclick = () => void w.toggleMaximize();
  $('#b-cerrar').onclick = () => void w.close();
  $('.titulo').ondblclick = (e) => (e.target as HTMLElement).hasAttribute('data-tauri-drag-region') && void w.toggleMaximize();
}

function dividirActivo(lado: 'derecha' | 'abajo', ruta?: string): void {
  const p = estado.activo;
  if (!p) return;
  const nuevo = new Panel([ruta ?? p.ruta]);
  dividir(p, lado, nuevo);
  void nuevo.activarPestana(0);
}

function enlazarBus(): void {
  const guardarLuego = debounce(guardar, 400);
  bus.on('disposicion', guardarLuego);
  bus.on('cambios', (dirs) => dirs.length && paneles().forEach((p) => p.alCambiar(dirs)));
  bus.on('portapapeles', () => paneles().forEach((p) => p.refrescarFilas()));
  bus.on('marcas', () => paneles().forEach((p) => p.alCambiarMarcas()));
  bus.on('activo', (p) => {
    const varios = paneles().length > 1;
    paneles().forEach((x) => x.el.classList.toggle('enfocado', varios && x === p));
    marcarActivo();
  });
  bus.on('seleccion', (p) => p === estado.activo && marcarActivo());
  bus.on('cerrarPanel', async (p) => {
    if (paneles().length > 1) quitar(p);
    else if (nativo && !estado.principal) (await import('@tauri-apps/api/window')).getCurrentWindow().close();
  });
  bus.on('dividir', ({ panel, ruta }) => {
    activar(panel);
    dividirActivo('derecha', ruta);
  });
  bus.on('aVentana', ({ panel, indice }) => void pestanaAVentana(panel, indice));
  let previo = { ...estado.ajustes };
  bus.on('ajustes', (a) => {
    if (a.miniaturas !== previo.miniaturas) paneles().forEach((p) => p.repintar());
    if (a.ocultos !== previo.ocultos || a.tamanosCarpetas !== previo.tamanosCarpetas) paneles().forEach((p) => void p.recargar(false));
    if (a.previa && !previo.previa) pintarPrevia(estado.activo, true);
    previo = { ...a };
  });
  // Cambios hechos fuera de Hialo (otra app, el Explorador…) en carpetas abiertas.
  escuchar('disco', (carpetas) => bus.emit('cambios', carpetas));
  escuchar('regla', (r) => aviso(`Regla automática «${r.nombre}» aplicada · Ctrl+Z para deshacer`));
  escuchar('tamano-carpeta', (d) => paneles().forEach((p) => p.tamanoCalculado(d.canal, d.ruta, d.tamano)));
  escuchar('busqueda', (d) => paneles().forEach((p) => p.progresoBusqueda(d.canal, d.encontrados, d.fin)));
}

/** Acciones con atajo configurable (Ajustes › Atajos de teclado). */
function comandos(): Comando[] {
  const nav = 'Navegación', ed = 'Edición', ven = 'Pestañas y ventanas', her = 'Herramientas';
  const g = (id: string, nombre: string, grupo: string, teclas: string[], ejecutar: Comando['ejecutar'], enCampos = false): Comando => ({ id, nombre, grupo, teclas, ejecutar, enCampos });
  return [
    g('paleta', 'Paleta de comandos', her, ['Ctrl+K', 'Ctrl+Shift+P'], () => abrirPaleta(), true),
    g('mapa', 'Mapa de uso de disco', her, ['Ctrl+Shift+M'], (p) => void abrirMapaUso(p.ruta), true),
    g('editor', 'Abrir en mi editor', her, ['Ctrl+Shift+E'], (p) => void abrirEnEditor(p.tab.sel.size ? p.seleccion() : [p.ruta]), true),
    g('terminal', 'Mostrar u ocultar la terminal', her, ['Ctrl+`'], () => alternarTerminal(), true),
    g('previa', 'Panel de vista previa', her, ['Alt+P'], () => $('#b-previa').click(), true),
    g('nuevaPestana', 'Nueva pestaña', ven, ['Ctrl+T'], (p) => void p.nuevaPestana(), true),
    g('cerrarPestana', 'Cerrar pestaña', ven, ['Ctrl+W'], (p) => p.cerrarPestana(), true),
    g('siguientePestana', 'Pestaña siguiente', ven, ['Ctrl+Tab'], (p) => void p.activarPestana((p.activa + 1) % p.pestanas.length), true),
    g('anteriorPestana', 'Pestaña anterior', ven, ['Ctrl+Shift+Tab'], (p) => void p.activarPestana((p.activa - 1 + p.pestanas.length) % p.pestanas.length), true),
    g('dividirDerecha', 'Dividir a la derecha', ven, ['Ctrl+\\'], () => dividirActivo('derecha'), true),
    g('dividirAbajo', 'Dividir hacia abajo', ven, ['Ctrl+Shift+\\'], () => dividirActivo('abajo'), true),
    g('nuevaVentana', 'Nueva ventana', ven, ['Ctrl+N'], (p) => void api.nuevaVentana(p.ruta), true),
    g('ruta', 'Escribir una ruta', nav, ['Ctrl+L'], (p) => p.editarRuta(), true),
    g('buscar', 'Buscar en subcarpetas', nav, ['Ctrl+F'], (p) => p.enfocarBusqueda(), true),
    g('recargar', 'Actualizar', nav, ['F5'], (p) => void p.recargar(), true),
    g('atras', 'Atrás', nav, ['Alt+ArrowLeft'], (p) => p.atras()),
    g('adelante', 'Adelante', nav, ['Alt+ArrowRight'], (p) => p.adelante()),
    g('copiarRuta', 'Copiar ruta', ed, ['Ctrl+Shift+C'], (p) => copiarRutas(p.tab.sel.size ? p.seleccion() : [p.ruta])),
    g('propiedades', 'Propiedades', nav, ['Alt+Intro'], (p) => abrirPropiedades(p.tab.sel.size === 1 ? p.seleccion()[0] : p.ruta)),
    g('arriba', 'Carpeta superior', nav, ['Alt+ArrowUp', 'Backspace'], (p) => void p.arriba()),
    g('vistaRapida', 'Vista rápida', nav, ['Espacio'], (p) => p.tab.sel.size === 1 && vistaRapida(p, p.seleccion()[0])),
    g('nuevaCarpeta', 'Nueva carpeta', ed, ['Ctrl+Shift+N'], (p) => void p.nuevaCarpeta(), true),
    g('deshacer', 'Deshacer', ed, ['Ctrl+Z'], () => void deshacer()),
    g('rehacer', 'Rehacer', ed, ['Ctrl+Y', 'Ctrl+Shift+Z'], () => void rehacer()),
    g('renombrar', 'Renombrar', ed, ['F2'], (p) => p.renombrar()),
    g('eliminar', 'Enviar a la papelera', ed, ['Supr'], (p) => p.eliminar()),
    g('comprimir', 'Comprimir en .zip', ed, ['Alt+Z'], (p) => p.comprimir()),
    g('extraer', 'Extraer .zip aquí', ed, ['Alt+X'], (p) => p.extraer()),
    g('copiar', 'Copiar', ed, ['Ctrl+C'], (p) => p.copiar(false)),
    g('cortar', 'Cortar', ed, ['Ctrl+X'], (p) => p.copiar(true)),
    g('pegar', 'Pegar', ed, ['Ctrl+V'], (p) => p.pegar()),
    g('todo', 'Seleccionar todo', ed, ['Ctrl+A'], (p) => p.seleccionar(p.entradas.map((x) => x.ruta))),
  ];
}

function accionesVim(p: Panel): AccionesVim {
  return {
    mover: (t, ampliar) => p.moverCursor(t, ampliar),
    abrir: (nueva) => p.seleccion().forEach((r) => p.abrir(r, nueva)),
    arriba: () => void p.arriba(),
    pestana: (d) => void p.activarPestana((p.activa + d + p.pestanas.length) % p.pestanas.length),
    buscar: () => p.enfocarBusqueda(),
    paleta: () => abrirPaleta(),
    copiar: () => p.copiar(false),
    cortar: () => p.copiar(true),
    pegar: () => p.pegar(),
    eliminar: () => p.eliminar(),
    renombrar: () => p.renombrar(),
    marcar: () => {
      const r = p.tab.ancla;
      if (!r) return;
      const s = new Set(p.tab.sel);
      if (s.has(r) && s.size > 1) s.delete(r);
      else s.add(r);
      p.seleccionar([...s], r);
    },
    deshacer: () => void deshacer(),
    rehacer: () => void rehacer(),
    limpiar: () => p.seleccionar([]),
  };
}

function atajos(): void {
  registrarComandos(comandos());
  const indicador = $('#vim');
  const pintarVim = (pend = '') => {
    indicador.classList.toggle('oculto', !estado.ajustes.vim);
    indicador.textContent = pend ? `NORMAL · ${pend}` : 'NORMAL';
  };
  alCambiarVim(pintarVim);
  bus.on('ajustes', () => pintarVim());
  pintarVim();
  window.addEventListener('keydown', (e) => {
    const p = estado.activo;
    const c = e.ctrlKey || e.metaKey, k = e.key;
    // Con una ventana de herramientas o el selector de etiquetas abiertos, la lista no recibe teclas.
    if (modalAbierto() || document.querySelector('.etiquetar')) return;
    if (mapaAbierto()) {
      if (k === 'Escape') cerrarMapaUso();
      else if (k === 'Backspace') subirMapa();
      // Deshacer un envío a la papelera hecho desde el mapa (luego ⟳ vuelve a analizar).
      else if (c && k.toLowerCase() === 'z') void deshacer();
      return;
    }
    if (rapidaAbierta()) {
      e.preventDefault();
      if (k === 'Escape' || k === ' ') cerrarRapida();
      else if (k === 'ArrowLeft') moverRapida(-1);
      else if (k === 'ArrowRight') moverRapida(1);
      return;
    }
    if (!p) return;
    const cmd = comandoDe(e);
    // El atajo de la terminal funciona también con el foco dentro; el resto de teclas son de la terminal.
    if (cmd?.id === 'terminal') {
      e.preventDefault();
      return cmd.ejecutar(p, e);
    }
    if ((e.target as HTMLElement).closest?.('#terminal')) return;
    if (k === 'Escape') {
      cerrarMenu();
      cerrarFiltros();
    }
    const t = e.target as HTMLElement;
    const enCampo = t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT';
    if (cmd?.enCampos) {
      e.preventDefault();
      return cmd.ejecutar(p, e);
    }
    // Ctrl+1…9: ir a la pestaña (9 = la última).
    if (c && !e.shiftKey && !e.altKey && /^Digit[1-9]$/.test(e.code)) {
      e.preventDefault();
      const n = Number(e.code.slice(5));
      return void p.activarPestana(n === 9 ? p.pestanas.length - 1 : n - 1);
    }
    if (enCampo) return;
    if (estado.ajustes.vim && teclaVim(e, accionesVim(p))) return e.preventDefault();
    if (cmd) {
      e.preventDefault();
      return cmd.ejecutar(p, e);
    }
    if (k === 'Enter') {
      const sel = p.seleccion();
      return sel.forEach((r) => p.abrir(r, sel.length > 1 || c));
    }
    if (['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'].includes(k) && !e.altKey && !c) {
      if (p.tab.vista === 'lista' && (k === 'ArrowLeft' || k === 'ArrowRight')) return;
      e.preventDefault();
      return p.moverCursor(k, e.shiftKey);
    }
    if (!estado.ajustes.vim && k.length === 1 && !c && !e.altKey && k !== ' ') p.saltarA(k);
  });
  window.addEventListener('pointerdown', (e) => !(e.target as HTMLElement).closest('#menu') && cerrarMenu());
  // Evitar el menú contextual del navegador fuera de nuestras zonas.
  window.addEventListener('contextmenu', (e) => !(e.target as HTMLElement).closest('input,textarea,pre') && e.preventDefault());
}

/** Acciones disponibles en la paleta de comandos (Ctrl+K). */
function acciones(): Accion[] {
  const p = estado.activo;
  if (!p) return [];
  const a = estado.ajustes;
  const ajustar = (k: 'ocultos' | 'miniaturas' | 'tamanosCarpetas' | 'anim' | 'vim') => () => {
    a[k] = !a[k];
    guardarAjustes();
  };
  return [
    { nombre: 'Nueva pestaña', icono: '＋', atajo: atajoDe('nuevaPestana'), ejecutar: () => void p.nuevaPestana() },
    { nombre: 'Nueva carpeta', icono: '📁', atajo: atajoDe('nuevaCarpeta'), ejecutar: () => void p.nuevaCarpeta() },
    { nombre: 'Buscar actualizaciones de Hialo', icono: '⟳', ejecutar: () => void buscarActualizaciones(false) },
    { nombre: 'Nueva ventana', icono: '⧠', atajo: atajoDe('nuevaVentana'), ejecutar: () => void api.nuevaVentana(p.ruta) },
    { nombre: 'Dividir a la derecha', icono: '◫', atajo: atajoDe('dividirDerecha'), ejecutar: () => dividirActivo('derecha') },
    { nombre: 'Dividir hacia abajo', icono: '⬓', atajo: atajoDe('dividirAbajo'), ejecutar: () => dividirActivo('abajo') },
    { nombre: 'Comprimir la selección en .zip', icono: '🗜', atajo: atajoDe('comprimir'), ejecutar: () => p.comprimir() },
    { nombre: 'Extraer el .zip seleccionado aquí', icono: '📤', atajo: atajoDe('extraer'), ejecutar: () => p.extraer() },
    { nombre: 'Deshacer', icono: '↶', atajo: atajoDe('deshacer'), ejecutar: () => void deshacer() },
    { nombre: 'Rehacer', icono: '↷', atajo: atajoDe('rehacer'), ejecutar: () => void rehacer() },
    { nombre: 'Buscar en subcarpetas', icono: '⌕', atajo: atajoDe('buscar'), ejecutar: () => p.enfocarBusqueda() },
    { nombre: 'Escribir una ruta', icono: '⌨', atajo: atajoDe('ruta'), ejecutar: () => p.editarRuta() },
    { nombre: 'Ver como lista', icono: '☰', ejecutar: () => p.cambiarVista('lista') },
    { nombre: 'Ver como cuadrícula', icono: '▦', ejecutar: () => p.cambiarVista('cuadricula') },
    { nombre: 'Ver como galería', icono: '🖼', ejecutar: () => p.cambiarVista('galeria') },
    { nombre: 'Etiquetas y colecciones de la selección…', icono: '🏷', ejecutar: () => {
      const sel = p.seleccion();
      if (!sel.length) return aviso('Selecciona primero algún archivo');
      const r = p.el.getBoundingClientRect();
      abrirEtiquetar(r.left + r.width / 2 - 130, r.top + 120, sel, p.marcasFilas);
    } },
    { nombre: 'Nueva colección', icono: '◆', ejecutar: () => void crearMarca('coleccion') },
    { nombre: 'Nueva etiqueta', icono: '🏷', ejecutar: () => void crearMarca('etiqueta') },
    { nombre: 'Renombrar varios elementos…', icono: '✎', atajo: atajoDe('renombrar'), ejecutar: () => (p.seleccion().length > 1 ? abrirRenombrado(p.seleccion()) : p.renombrar()) },
    { nombre: 'Reglas de organización…', icono: '⚙', ejecutar: () => abrirReglas(p.ruta) },
    { nombre: 'Buscar duplicados en esta carpeta…', icono: '⧉', ejecutar: () => abrirDuplicados(p.ruta) },
    { nombre: 'Guardar espacio de trabajo…', icono: '🗂', ejecutar: () => void guardarEspacio() },
    ...org.espacios.map((e) => ({ nombre: `Abrir espacio «${e.nombre}»`, icono: '🗂', ejecutar: () => abrirEspacio(e.nombre) })),
    { nombre: 'Mapa de uso de disco de esta carpeta', icono: '◩', atajo: atajoDe('mapa'), ejecutar: () => void abrirMapaUso(p.ruta) },
    { nombre: 'Agrupar por tipo', icono: '▤', ejecutar: () => p.agruparPor('tipo') },
    { nombre: 'Agrupar por fecha', icono: '▤', ejecutar: () => p.agruparPor('fecha') },
    { nombre: 'Agrupar por tamaño', icono: '▤', ejecutar: () => p.agruparPor('tamano') },
    { nombre: 'Quitar grupos', icono: '▤', ejecutar: () => p.agruparPor('nada') },
    { nombre: a.ocultos ? 'Ocultar archivos ocultos' : 'Mostrar archivos ocultos', icono: '👁', ejecutar: ajustar('ocultos') },
    { nombre: a.miniaturas ? 'Desactivar miniaturas' : 'Activar miniaturas', icono: '🖼', ejecutar: ajustar('miniaturas') },
    { nombre: a.tamanosCarpetas ? 'No calcular tamaños de carpetas' : 'Calcular tamaños de carpetas', icono: '⚖', ejecutar: ajustar('tamanosCarpetas') },
    { nombre: 'Panel de vista previa', icono: '◧', atajo: atajoDe('previa'), ejecutar: () => $('#b-previa').click() },
    { nombre: 'Personalizar apariencia', icono: '⚙', ejecutar: () => $('#b-ajustes').click() },
    { nombre: 'Personalizar atajos de teclado…', icono: '⌨', ejecutar: () => abrirAtajos() },
    { nombre: 'Plugins…', icono: '🧩', ejecutar: () => abrirPlugins() },
    { nombre: 'Preguntar a Claude sobre esta carpeta…', icono: '✦', ejecutar: () => preguntarIa(p.ruta) },
    { nombre: 'Organizar esta carpeta con Claude…', icono: '✦', ejecutar: () => organizarIa(p.ruta) },
    { nombre: 'Ajustes de la IA (Claude)…', icono: '✦', ejecutar: () => void abrirAjustesIa() },
    { nombre: a.vim ? 'Desactivar el modo Vim' : 'Activar el modo Vim', icono: '⌨', ejecutar: ajustar('vim') },
    { nombre: 'Actualizar', icono: '⟳', atajo: atajoDe('recargar'), ejecutar: () => void p.recargar() },
    { nombre: 'Fijar esta carpeta en el lateral', icono: '📌', ejecutar: () => fijar([p.ruta]) },
    { nombre: 'Abrir en mi editor', icono: '✎', atajo: atajoDe('editor'), ejecutar: () => void abrirEnEditor(p.tab.sel.size ? p.seleccion() : [p.ruta]) },
    { nombre: 'Terminal integrada', icono: '>_', atajo: atajoDe('terminal'), ejecutar: () => alternarTerminal() },
    { nombre: 'Limpiar proyectos (node_modules, target…)', icono: '🧹', ejecutar: () => abrirLimpieza(p.ruta) },
    { nombre: 'Historial de versiones de esta carpeta', icono: '🕘', ejecutar: () => abrirHistorialCarpeta(p.ruta) },
    { nombre: 'Nueva bóveda cifrada', icono: '🔐', ejecutar: () => crearBoveda(p.ruta) },
    ...bovedasConocidas().map((b) => ({ nombre: `Abrir bóveda «${b.split(/[\\/]/).pop()!.replace(/\.boveda$/, '')}»`, icono: '🔒', ejecutar: () => abrirBoveda(b) })),
    { nombre: 'Sincronizar con otra unidad', icono: '⇄', ejecutar: () => abrirSincronizacion(p.ruta) },
    ...(p.git ? [{ nombre: `Git: ir a la raíz del repositorio (${p.git.rama})`, icono: '⎇', ejecutar: () => void p.ir(p.git!.raiz) }] : []),
  ];
}

async function arrancar(): Promise<void> {
  crearCapasArrastre();
  iniciarAjustes();
  iniciarPrevia();
  enlazarBus();
  atajos();
  iniciarTareas($('#tareas'));
  iniciarPaleta($('#paleta'), acciones);
  iniciarMapaUso($('#mapa'));
  iniciarOrganizar($('#organizar'));
  iniciarTerminal($('#terminal'));
  void refrescarVersionadas();
  void refrescarPlugins();
  void refrescarIa();
  void iniciarHerramientas();
  iniciarActualizaciones();
  iniciarRaton();
  $('#b-mapa').onclick = () => estado.activo && void abrirMapaUso(estado.activo.ruta);
  void refrescarHistorial();
  void controlesVentana();
  void iniciarArrastreExterno();
  $('#b-dividir').onclick = () => dividirActivo('derecha');

  const accesos = await iniciarLateral();
  const inicio = accesos[0]?.ruta ?? (nativo ? 'C:\\' : '/');
  Panel.inicio = inicio;
  const rutaUrl = new URLSearchParams(location.search).get('ruta');
  if (rutaUrl || !restaurar()) iniciar([rutaUrl ?? inicio]);
  pintar();
  for (const p of paneles()) await p.activarPestana(p.activa, false);
  activar(paneles()[0]);
  paneles()[0].enfocarLista();
}

void arrancar();
