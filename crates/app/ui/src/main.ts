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
import { abrirEspacio, abrirEtiquetar, crearMarca, guardarEspacio, iniciarOrganizar } from './componentes/Organizar';
import { abrirReglas } from './componentes/Reglas';
import { abrirRenombrado } from './componentes/Renombrar';
import { org } from './org';
import { $, debounce } from './util';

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

function atajos(): void {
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
    // Ctrl+` muestra u oculta la terminal; con el foco dentro, el resto de teclas son de la terminal.
    if (c && e.code === 'Backquote') {
      e.preventDefault();
      return alternarTerminal();
    }
    if ((e.target as HTMLElement).closest?.('#terminal')) return;
    if (!p) return;
    if (k === 'Escape') {
      cerrarMenu();
      cerrarFiltros();
    }
    // Atajos que funcionan aunque el foco esté en un campo de texto.
    const global: Record<string, () => void> = {
      k: () => abrirPaleta(),
      m: () => void (e.shiftKey && abrirMapaUso(p.ruta)),
      e: () => void (e.shiftKey && abrirEnEditor(p.tab.sel.size ? p.seleccion() : [p.ruta])),
      p: () => void (e.shiftKey && abrirPaleta()),
      t: () => void p.nuevaPestana(),
      w: () => p.cerrarPestana(),
      l: () => p.editarRuta(),
      f: () => p.enfocarBusqueda(),
      '\\': () => dividirActivo(e.shiftKey ? 'abajo' : 'derecha'),
      n: () => (e.shiftKey ? void p.nuevaCarpeta() : void api.nuevaVentana(p.ruta)),
    };
    if (c && global[k.toLowerCase()]) {
      e.preventDefault();
      return global[k.toLowerCase()]();
    }
    if (c && k === 'Tab') {
      e.preventDefault();
      return void p.activarPestana((p.activa + (e.shiftKey ? -1 : 1) + p.pestanas.length) % p.pestanas.length);
    }
    if (c && /^[1-9]$/.test(k)) {
      e.preventDefault();
      return void p.activarPestana(k === '9' ? p.pestanas.length - 1 : Number(k) - 1);
    }
    if (k === 'F5') {
      e.preventDefault();
      return void p.recargar();
    }
    if (e.altKey && k.toLowerCase() === 'p') {
      e.preventDefault();
      return $('#b-previa').click();
    }
    const t = e.target as HTMLElement;
    if (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA') return;
    if (e.altKey && k === 'ArrowLeft') return p.atras();
    if (e.altKey && k === 'ArrowRight') return p.adelante();
    if ((e.altKey && k === 'ArrowUp') || k === 'Backspace') return void p.arriba();
    if (c && !e.shiftKey && k.toLowerCase() === 'z') return void deshacer();
    if (c && (k.toLowerCase() === 'y' || (e.shiftKey && k.toLowerCase() === 'z'))) return void rehacer();
    if (k === 'F2') return p.renombrar();
    if (k === 'Delete') return p.eliminar();
    if (c && k.toLowerCase() === 'c') return p.copiar(false);
    if (c && k.toLowerCase() === 'x') return p.copiar(true);
    if (c && k.toLowerCase() === 'v') return p.pegar();
    if (c && k.toLowerCase() === 'a') {
      e.preventDefault();
      return p.seleccionar(p.entradas.map((x) => x.ruta));
    }
    if (k === 'Enter') {
      const sel = p.seleccion();
      return sel.forEach((r) => p.abrir(r, sel.length > 1 || e.ctrlKey));
    }
    if (k === ' ' && p.tab.sel.size === 1) {
      e.preventDefault();
      return vistaRapida(p, p.seleccion()[0]);
    }
    if (['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageUp', 'PageDown'].includes(k)) {
      if (p.tab.vista === 'lista' && (k === 'ArrowLeft' || k === 'ArrowRight')) return;
      e.preventDefault();
      return p.moverCursor(k, e.shiftKey);
    }
    if (k.length === 1 && !c && !e.altKey && k !== ' ') p.saltarA(k);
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
  const ajustar = (k: 'ocultos' | 'miniaturas' | 'tamanosCarpetas' | 'anim') => () => {
    a[k] = !a[k];
    guardarAjustes();
  };
  return [
    { nombre: 'Nueva pestaña', icono: '＋', atajo: 'Ctrl+T', ejecutar: () => void p.nuevaPestana() },
    { nombre: 'Nueva carpeta', icono: '📁', atajo: 'Ctrl+Shift+N', ejecutar: () => void p.nuevaCarpeta() },
    { nombre: 'Nueva ventana', icono: '⧠', atajo: 'Ctrl+N', ejecutar: () => void api.nuevaVentana(p.ruta) },
    { nombre: 'Dividir a la derecha', icono: '◫', atajo: 'Ctrl+\\', ejecutar: () => dividirActivo('derecha') },
    { nombre: 'Dividir hacia abajo', icono: '⬓', atajo: 'Ctrl+Shift+\\', ejecutar: () => dividirActivo('abajo') },
    { nombre: 'Deshacer', icono: '↶', atajo: 'Ctrl+Z', ejecutar: () => void deshacer() },
    { nombre: 'Rehacer', icono: '↷', atajo: 'Ctrl+Y', ejecutar: () => void rehacer() },
    { nombre: 'Buscar en subcarpetas', icono: '⌕', atajo: 'Ctrl+F', ejecutar: () => p.enfocarBusqueda() },
    { nombre: 'Escribir una ruta', icono: '⌨', atajo: 'Ctrl+L', ejecutar: () => p.editarRuta() },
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
    { nombre: 'Renombrar varios elementos…', icono: '✎', atajo: 'F2', ejecutar: () => (p.seleccion().length > 1 ? abrirRenombrado(p.seleccion()) : p.renombrar()) },
    { nombre: 'Reglas de organización…', icono: '⚙', ejecutar: () => abrirReglas(p.ruta) },
    { nombre: 'Buscar duplicados en esta carpeta…', icono: '⧉', ejecutar: () => abrirDuplicados(p.ruta) },
    { nombre: 'Guardar espacio de trabajo…', icono: '🗂', ejecutar: () => void guardarEspacio() },
    ...org.espacios.map((e) => ({ nombre: `Abrir espacio «${e.nombre}»`, icono: '🗂', ejecutar: () => abrirEspacio(e.nombre) })),
    { nombre: 'Mapa de uso de disco de esta carpeta', icono: '◩', atajo: 'Ctrl+Shift+M', ejecutar: () => void abrirMapaUso(p.ruta) },
    { nombre: 'Agrupar por tipo', icono: '▤', ejecutar: () => p.agruparPor('tipo') },
    { nombre: 'Agrupar por fecha', icono: '▤', ejecutar: () => p.agruparPor('fecha') },
    { nombre: 'Agrupar por tamaño', icono: '▤', ejecutar: () => p.agruparPor('tamano') },
    { nombre: 'Quitar grupos', icono: '▤', ejecutar: () => p.agruparPor('nada') },
    { nombre: a.ocultos ? 'Ocultar archivos ocultos' : 'Mostrar archivos ocultos', icono: '👁', ejecutar: ajustar('ocultos') },
    { nombre: a.miniaturas ? 'Desactivar miniaturas' : 'Activar miniaturas', icono: '🖼', ejecutar: ajustar('miniaturas') },
    { nombre: a.tamanosCarpetas ? 'No calcular tamaños de carpetas' : 'Calcular tamaños de carpetas', icono: '⚖', ejecutar: ajustar('tamanosCarpetas') },
    { nombre: 'Panel de vista previa', icono: '◧', atajo: 'Alt+P', ejecutar: () => $('#b-previa').click() },
    { nombre: 'Personalizar apariencia', icono: '⚙', ejecutar: () => $('#b-ajustes').click() },
    { nombre: 'Actualizar', icono: '⟳', atajo: 'F5', ejecutar: () => void p.recargar() },
    { nombre: 'Fijar esta carpeta en el lateral', icono: '📌', ejecutar: () => fijar([p.ruta]) },
    { nombre: 'Abrir en mi editor', icono: '✎', atajo: 'Ctrl+Shift+E', ejecutar: () => void abrirEnEditor(p.tab.sel.size ? p.seleccion() : [p.ruta]) },
    { nombre: 'Terminal integrada', icono: '>_', atajo: 'Ctrl+`', ejecutar: () => alternarTerminal() },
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
  void iniciarHerramientas();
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
