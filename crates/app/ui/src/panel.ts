// Un panel del explorador: pestañas propias, barra de navegación, filtros y lista de archivos.
// Puede haber varios paneles en la ventana (vista dividida).
import { atajoDe } from './atajos';
import { accionesDePlugins } from './componentes/Plugins';
import { estadoIa, nombresIa, organizarIa, preguntarIa, resumirIa } from './componentes/IA';
import { api, urlMiniatura } from './api';
import { abrirMapaUso } from './componentes/MapaUso';
import { abrirDiff, abrirEnEditor, abrirLimpieza, menuRama, MARCADORES_PROYECTO, LETRA_GIT, NOMBRE_CAMBIO, NOMBRE_TIPO } from './componentes/Desarrollo';
import { abrirTerminal } from './componentes/Terminal';
import { abrirBoveda, bovedasConocidas, crearBoveda } from './componentes/Boveda';
import { abrirHistorialCarpeta, abrirVersiones, carpetaVersionada } from './componentes/Versiones';
import { abrirSincronizacion } from './componentes/Sincronizar';
import { abrirDuplicados } from './componentes/Duplicados';
import { abrirEtiquetar } from './componentes/Organizar';
import { abrirReglas } from './componentes/Reglas';
import { itemCopiarRuta, itemPropiedades, opcionesSistema } from './shell';
import { abrirRenombrado } from './componentes/Renombrar';
import { esVirtual, idDeRuta, org } from './org';
import { iniciarArrastreArchivos, iniciarArrastrePestana } from './arrastre';
import { activar, anotarReciente, bus, estado, fijar } from './estado';
import { abrirFiltros } from './filtros';
import { iniciarLazo } from './lazo';
import { deshacer, historial, rehacer } from './historial';
import { ListaVirtual, type Grupo } from './lista';
import { agrupar, type Agrupar } from './grupos';
import { aviso, menu, pedirTexto, type ItemMenu } from './ui';
import { filtroVacio, type EstadoGit, type Proyecto, type Entrada, type Filtro, type Listado, type Orden, type Pestana, type Vista } from './tipos';
import { $, $$, debounce, dentroDe, el, escapar, esZip, fmtFecha, fmtTam, icono, mismaRuta, nombreDe, nuevoId, padreDe, sep, tieneMiniatura, tipoLegible } from './util';

const SIGUIENTE_VISTA: Record<Vista, Vista> = { lista: 'cuadricula', cuadricula: 'galeria', galeria: 'lista' };
const ICONO_VISTA: Record<Vista, string> = { lista: '☰', cuadricula: '▦', galeria: '🖼' };
const NOMBRE_VISTA: Record<Vista, string> = { lista: 'lista', cuadricula: 'cuadrícula', galeria: 'galería' };

/** Nombre visible de una ruta (las colecciones y etiquetas son rutas virtuales «marca:<id>»). */
function tituloRuta(r: string): string {
  if (esVirtual(r)) return org.marcas.get(idDeRuta(r))?.nombre ?? 'Colección';
  return nombreDe(r) || r;
}

export function nuevaPestana(ruta: string): Pestana {
  return { id: nuevoId('t'), ruta, hist: [], idx: -1, orden: 'nombre', asc: true, filtro: filtroVacio(), vista: 'lista', agrupar: 'nada', busqueda: null, scroll: 0, sel: new Set(), ancla: null };
}

/** Nombre con las letras que coinciden con la búsqueda resaltadas. */
function resaltar(e: Entrada): string {
  if (!e.coincide?.length) return escapar(e.nombre);
  const marcas = new Set(e.coincide);
  let html = '', dentro = false;
  [...e.nombre].forEach((c, i) => {
    const m = marcas.has(i);
    if (m !== dentro) html += m ? '<mark>' : '</mark>';
    dentro = m;
    html += escapar(c);
  });
  return dentro ? html + '</mark>' : html;
}

function resaltarFragmento(f: NonNullable<Entrada['fragmento']>): string {
  const cs = [...f.texto];
  let html = '', pos = 0;
  for (const [a, b] of f.resaltado) {
    html += escapar(cs.slice(pos, a).join('')) + '<mark>' + escapar(cs.slice(a, b).join('')) + '</mark>';
    pos = b;
  }
  return html + escapar(cs.slice(pos).join(''));
}

export const filtroActivo = (f: Filtro): number =>
  (f.tipos.length ? 1 : 0) + (f.tam_min != null || f.tam_max != null ? 1 : 0) + (f.desde != null || f.hasta != null ? 1 : 0) + (f.texto ? 1 : 0) +
  (f.extensiones?.length ? 1 : 0) + (f.carpeta ? 1 : 0);

const HTML = `
  <div class="tira" data-tauri-drag-region><div class="pestanas"></div><button class="mas" title="Nueva pestaña (Ctrl+T)">＋</button></div>
  <div class="barra">
    <button class="icono b-atras" title="Atrás (Alt+←)">‹</button>
    <button class="icono b-adelante" title="Adelante (Alt+→)">›</button>
    <button class="icono b-arriba" title="Subir (Alt+↑)">↑</button>
    <button class="icono b-recargar" title="Actualizar (F5)">⟳</button>
    <div class="ruta" title="Clic en el espacio vacío para escribir una ruta"></div>
    <input class="ruta-input oculto" spellcheck="false">
    <label class="buscar"><span>⌕</span><input placeholder="Buscar en subcarpetas…" spellcheck="false"><button class="b-limpiar oculto" title="Limpiar">✕</button><button class="b-contenido" title="Buscar también dentro de los archivos (texto, código y PDF)">Aa</button></label>
  </div>
  <div class="acciones">
    <button class="a-nueva" title="Nueva carpeta (Ctrl+Shift+N)"><i>＋</i><span>Carpeta</span></button>
    <button class="a-copiar" title="Copiar (Ctrl+C)"><i>⧉</i><span>Copiar</span></button>
    <button class="a-cortar" title="Cortar (Ctrl+X)"><i>✂</i><span>Cortar</span></button>
    <button class="a-pegar" title="Pegar (Ctrl+V)"><i>📋</i><span>Pegar</span></button>
    <button class="a-renombrar" title="Renombrar (F2)"><i>✎</i><span>Renombrar</span></button>
    <button class="a-eliminar peligro" title="Enviar a la papelera (Supr)"><i>🗑</i><span>Eliminar</span></button>
    <span class="flex"></span>
    <button class="a-filtros" title="Filtrar y ordenar"><i>⚲</i><span>Filtros</span><b class="insignia oculto"></b></button>
    <button class="a-vista" title="Cambiar vista">▦</button>
  </div>
  <div class="chips"></div>
  <div class="cabecera"><span data-k="nombre">Nombre</span><span data-k="modificado">Modificado</span><span data-k="tipo">Tipo</span><span data-k="tamano">Tamaño</span></div>
  <div class="archivos" tabindex="0"></div>
  <div class="estado-panel"><span class="e-n"></span><span class="e-sel"></span><span class="flex"></span><button class="e-proy oculto"></button><button class="e-git oculto"></button></div>`;

export class Panel {
  /** Carpeta a la que volver si una ruta no existe (la del usuario). */
  static inicio = '/';
  readonly id = nuevoId('panel');
  readonly el = el('section', 'panel', HTML);
  pestanas: Pestana[] = [];
  activa = 0;
  entradas: Entrada[] = [];
  private indice = new Map<string, number>();
  private total = 0;
  private buscando: { n: number; fin: boolean } | null = null;
  private lista: ListaVirtual;
  private suprimirClic = false;
  private solicitud = 0;

  constructor(rutas: string[], activa = 0) {
    this.pestanas = rutas.map(nuevaPestana);
    this.activa = Math.max(0, Math.min(activa, this.pestanas.length - 1));
    this.lista = new ListaVirtual($('.archivos', this.el), {
      crear: (e) => this.crearFila(e),
      actualizar: (n, e) => this.actualizarFila(n, e),
    });
    this.eventos();
  }

  get tab(): Pestana {
    return this.pestanas[this.activa];
  }
  get ruta(): string {
    return this.tab?.ruta ?? '';
  }
  private $ = <T extends Element = HTMLElement>(s: string) => $<T>(s, this.el);

  // ---------------------------------------------------------------- pestañas
  pintarPestanas(): void {
    const c = this.$('.pestanas');
    c.innerHTML = this.pestanas
      .map((t, i) => `<div class="pestana${i === this.activa ? ' activa' : ''}" data-i="${i}" title="${escapar(t.ruta)}">
        <span class="pi">${t.busqueda ? '⌕' : esVirtual(t.ruta) ? '◆' : '📁'}</span><span class="tt">${escapar(t.busqueda ? `«${t.busqueda}»` : tituloRuta(t.ruta))}</span>
        <button class="x" data-cerrar="${i}" title="Cerrar (Ctrl+W)">✕</button></div>`)
      .join('');
    c.querySelector('.activa')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    bus.emit('disposicion', null);
  }

  async activarPestana(i: number, guardarScroll = true): Promise<void> {
    if (i < 0 || i >= this.pestanas.length) return;
    if (guardarScroll && this.tab) this.tab.scroll = this.lista.cont.scrollTop;
    this.activa = i;
    this.pintarPestanas();
    const t = this.tab;
    const input = this.$<HTMLInputElement>('.buscar input');
    input.value = t.busqueda ?? '';
    this.$('.b-limpiar').classList.toggle('oculto', !t.busqueda);
    this.$('.b-contenido').classList.toggle('on', !!t.enContenido);
    input.placeholder = t.enContenido ? 'Buscar dentro de los archivos…' : 'Buscar en subcarpetas…';
    if (t.busqueda) await this.consultar({ animar: true });
    else await this.ir(t.ruta, { historial: t.hist.length === 0, conservarScroll: true });
  }

  async nuevaPestana(ruta = this.ruta, activarla = true): Promise<void> {
    this.pestanas.push(nuevaPestana(ruta));
    if (activarla) await this.activarPestana(this.pestanas.length - 1);
    else this.pintarPestanas();
  }

  /** Inserta una pestaña existente (venida de otro panel). */
  async insertarPestana(t: Pestana, indice = this.pestanas.length): Promise<void> {
    const vacio = this.pestanas.length === 0;
    if (!vacio) this.tab.scroll = this.lista.cont.scrollTop;
    this.pestanas.splice(indice, 0, t);
    this.activa = indice;
    await this.activarPestana(indice, false);
  }

  /** Quita una pestaña y la devuelve. Si el panel queda vacío lo decide quien llama. */
  sacarPestana(i: number): Pestana {
    const [t] = this.pestanas.splice(i, 1);
    t.scroll = i === this.activa ? this.lista.cont.scrollTop : t.scroll;
    void api.cancelarTamanos(t.id);
    if (this.activa >= this.pestanas.length || i < this.activa) this.activa = Math.max(0, this.activa - 1);
    if (this.pestanas.length) void this.activarPestana(this.activa, false);
    return t;
  }

  cerrarPestana(i = this.activa): void {
    const t = this.pestanas[i];
    if (!t) return;
    if (this.pestanas.length === 1) {
      bus.emit('cerrarPanel', this);
      return;
    }
    if (t.busqueda) void api.cancelarBusqueda(t.id);
    this.sacarPestana(i);
  }

  destruir(): void {
    void api.vigilar(this.idVigilancia, null);
    for (const t of this.pestanas) {
      void api.cancelarTamanos(t.id);
      if (t.busqueda) void api.cancelarBusqueda(t.id);
    }
    this.el.remove();
  }

  // ---------------------------------------------------------------- navegación
  async ir(ruta: string, { historial = true, conservarScroll = false, forzar = true } = {}): Promise<void> {
    const t = this.tab;
    const cambio = !mismaRuta(t.ruta, ruta);
    const previa = t.ruta;
    if (t.busqueda) {
      void api.cancelarBusqueda(t.id);
      t.busqueda = null;
      this.$<HTMLInputElement>('.buscar input').value = '';
      this.$('.b-limpiar').classList.add('oculto');
    }
    // Lo que se calculaba para la carpeta anterior ya no sirve: soltarlo antes de leer la nueva.
    if (cambio) void api.cancelarTamanos(t.id);
    t.ruta = ruta;
    try {
      await this.consultar({ forzar, animar: cambio || !conservarScroll, scroll: conservarScroll ? t.scroll : cambio ? 0 : undefined });
    } catch (e) {
      aviso(String(e), true);
      // Una pestaña restaurada cuya carpeta ya no existe vuelve a la carpeta de inicio.
      if (!t.hist.length && !mismaRuta(ruta, Panel.inicio)) return this.ir(Panel.inicio);
      t.ruta = previa;
      return;
    }
    if (cambio) {
      if (!esVirtual(ruta)) anotarReciente(ruta);
      t.sel.clear();
      t.ancla = null;
      t.filtro.texto = '';
    }
    if (historial) {
      t.hist = t.hist.slice(0, t.idx + 1);
      if (!t.hist.length || !mismaRuta(t.hist[t.hist.length - 1], ruta)) t.hist.push(ruta);
      t.idx = t.hist.length - 1;
    }
    this.pintarRuta();
    this.pintarPestanas();
    this.actualizarNav();
    this.pedirTamanos();
    bus.emit('seleccion', this);
  }

  atras(): void {
    const t = this.tab;
    if (t.idx > 0) void this.ir(t.hist[--t.idx], { historial: false });
  }
  adelante(): void {
    const t = this.tab;
    if (t.idx < t.hist.length - 1) void this.ir(t.hist[++t.idx], { historial: false });
  }
  async arriba(): Promise<void> {
    const p = await api.carpetaPadre(this.ruta);
    if (p) await this.ir(p);
  }
  recargar(forzar = true): Promise<void> {
    return this.ir(this.ruta, { historial: false, conservarScroll: true, forzar });
  }

  private actualizarNav(): void {
    const t = this.tab;
    this.$<HTMLButtonElement>('.b-atras').disabled = t.idx <= 0;
    this.$<HTMLButtonElement>('.b-adelante').disabled = t.idx >= t.hist.length - 1;
  }

  private pintarRuta(): void {
    const r = this.ruta, s = sep(r);
    if (esVirtual(r)) {
      const m = org.marcas.get(idDeRuta(r));
      this.$('.ruta').innerHTML = `<span class="mig-busqueda"><i class="punto" style="background:${escapar(m?.color ?? '#888')}"></i> ${escapar(m ? `${m.clase === 'coleccion' ? 'Colección' : 'Etiqueta'} «${m.nombre}»` : 'Colección')}</span>`;
      return;
    }
    const partes = r.split(/[\\/]/).filter(Boolean);
    const absoluta = r.startsWith('/');
    let acc = absoluta ? '/' : '';
    let html = absoluta ? `<span class="mig" data-r="/">/</span>` : '';
    partes.forEach((p, i) => {
      if (i === 0 && !absoluta) acc = /^[A-Za-z]:$/.test(p) ? p + s : p;
      else acc = (acc.endsWith(s) ? acc : acc + s) + p;
      html += `${i || absoluta ? '<span class="sep">›</span>' : ''}<span class="mig" data-r="${escapar(acc)}">${escapar(p)}</span>`;
    });
    if (this.tab.busqueda) html += `<span class="sep">›</span><span class="mig-busqueda">Resultados de «${escapar(this.tab.busqueda)}»</span>`;
    this.$('.ruta').innerHTML = html;
  }

  // ---------------------------------------------------------------- consulta al núcleo
  /** El listado mostrado es un adelanto de una carpeta grande. */
  private parcial = false;
  /** Canal con el que Rust vigila la carpeta que muestra este panel. */
  private readonly idVigilancia = nuevoId('vig');
  private grupos: Grupo[] = [];

  async consultar({ forzar = false, animar = false, scroll }: { forzar?: boolean; animar?: boolean; scroll?: number } = {}): Promise<void> {
    const t = this.tab;
    const n = ++this.solicitud;
    const vigente = () => n === this.solicitud && t === this.tab; // si no, llegó una respuesta más nueva
    let adelantado = false;
    const virtual = esVirtual(t.ruta);
    const rutas = virtual ? await api.rutasMarca(idDeRuta(t.ruta)) : [];
    const l = await api.consultar(
      {
        origen: t.busqueda ? { tipo: 'busqueda', canal: t.id } : virtual ? { tipo: 'rutas', rutas } : { tipo: 'carpeta', ruta: t.ruta },
        orden: t.busqueda ? (t.ordenBusqueda ?? 'relevancia') : t.orden, asc: t.asc, ocultos: estado.ajustes.ocultos, filtro: t.filtro, forzar,
      },
      (parcial) => {
        if (!vigente()) return;
        adelantado = true;
        this.mostrar(parcial, animar, scroll);
      },
    );
    if (!vigente()) return;
    void api.vigilar(this.idVigilancia, t.busqueda || virtual ? null : t.ruta);
    // Tras un adelanto no se anima ni se mueve el scroll otra vez: el usuario ya está viendo la lista.
    this.mostrar(l, animar && !adelantado, adelantado ? undefined : scroll);
  }

  private mostrar(l: Listado, animar: boolean, scroll: number | undefined): void {
    const t = this.tab;
    this.parcial = l.parcial;
    const g = agrupar(l.entradas, t.agrupar ?? 'nada');
    this.grupos = g.grupos;
    this.entradas = g.entradas;
    this.total = l.total;
    this.indice = new Map(l.entradas.map((e, i) => [e.ruta, i]));
    for (const r of t.sel) if (!this.indice.has(r)) t.sel.delete(r);
    this.lista.fijar(this.entradas, { animar: animar && estado.ajustes.anim, vista: t.vista, grupos: this.grupos });
    if (scroll !== undefined) this.lista.cont.scrollTop = scroll;
    this.pintarCabecera();
    this.pintarChips();
    void this.cargarMarcas();
    this.cargarDesarrollo();
    this.pintarEstado();
  }

  // ---------------------------------------------------------------- Git y proyectos
  /** Estado Git de la carpeta mostrada (null fuera de un repositorio). */
  git: EstadoGit | null = null;
  proyecto: Proyecto | null = null;
  private cargarDesarrollo = debounce(() => void this.leerDesarrollo(), 150);

  private async leerDesarrollo(): Promise<void> {
    const t = this.tab, ruta = t.ruta;
    if (t.busqueda || esVirtual(ruta)) {
      this.git = this.proyecto = null;
      return this.pintarDesarrollo();
    }
    const esProyecto = this.entradas.some((e) => !e.es_dir && (MARCADORES_PROYECTO.has(e.nombre) || /\.(csproj|fsproj|vbproj|sln)$/i.test(e.nombre)));
    const [g, p] = await Promise.all([api.estadoGit(ruta).catch(() => null), esProyecto ? api.proyectoEn(ruta).catch(() => null) : Promise.resolve(null)]);
    if (t !== this.tab || ruta !== t.ruta) return;
    const cambio = JSON.stringify(g?.cambios ?? null) !== JSON.stringify(this.git?.cambios ?? null);
    this.git = g;
    this.proyecto = p && p.limpiables.some((l) => l.tamano > 0) ? p : null;
    this.pintarDesarrollo();
    if (cambio) this.lista.refrescar();
  }

  private pintarDesarrollo(): void {
    const g = this.git, b = this.$('.e-git');
    b.classList.toggle('oculto', !g);
    if (g) {
      const sinc = `${g.adelante ? ` ↑${g.adelante}` : ''}${g.atras ? ` ↓${g.atras}` : ''}`;
      b.innerHTML = `<i>⎇</i> ${escapar(g.rama)}${sinc}${g.total ? ` <b>±${g.total > 999 ? '999+' : g.total}</b>` : ''}`;
      b.title = `Repositorio: ${g.raiz}\n${g.separado ? 'HEAD separado' : `Rama ${g.rama}`}${g.adelante || g.atras ? ` · ${g.adelante} por subir, ${g.atras} por bajar` : ''}\n${g.total} cambio${g.total === 1 ? '' : 's'} en esta carpeta`;
    }
    const p = this.proyecto, bp = this.$('.e-proy');
    bp.classList.toggle('oculto', !p);
    if (p) {
      const total = p.limpiables.reduce((s, l) => s + l.tamano, 0);
      bp.innerHTML = `<i>🧹</i> ${fmtTam(total)} regenerables`;
      bp.title = `Proyecto ${p.tipos.map((x) => NOMBRE_TIPO[x]).join(' + ')}: ${p.limpiables.map((l) => `${l.nombre} (${fmtTam(l.tamano)})`).join(', ')}\nClic para limpiar (va a la papelera, se puede deshacer)`;
    }
  }

  private reconsultar = debounce(() => void this.consultar(), 120);

  private pedirTamanos(): void {
    if (!estado.ajustes.tamanosCarpetas || this.tab.busqueda) return;
    const dirs = this.entradas.filter((e) => e.es_dir).map((e) => e.ruta);
    if (dirs.length) void api.calcularTamanos(this.tab.id, dirs);
  }

  /** Evento del núcleo: terminó el cálculo del tamaño de una carpeta. */
  tamanoCalculado(canal: string, ruta: string, tamano: number): void {
    if (canal !== this.tab.id) return;
    const i = this.indice.get(ruta);
    if (i === undefined) return;
    this.entradas[i].tamano = tamano;
    const n = this.lista.nodo(ruta);
    if (n) this.actualizarFila(n, this.entradas[i]);
    const f = this.tab.filtro;
    // El orden o el filtro por tamaño dependen del dato nuevo: reordenar en Rust.
    if (this.tab.orden === 'tamano' || f.tam_min != null || f.tam_max != null) this.reconsultar();
    if (this.tab.sel.has(ruta)) bus.emit('seleccion', this);
  }

  progresoBusqueda(canal: string, n: number, fin: boolean): void {
    if (canal !== this.tab.id || !this.tab.busqueda) return;
    this.buscando = { n, fin };
    this.reconsultar();
  }

  private buscar = debounce((texto: string) => {
    const t = this.tab;
    texto = texto.trim();
    if (!texto) return this.limpiarBusqueda();
    if (!t.busqueda) t.ordenBusqueda = null;
    t.busqueda = texto;
    t.sel.clear();
    this.buscando = { n: 0, fin: false };
    void api.buscar(t.id, t.ruta, texto, !!t.enContenido);
    this.pintarRuta();
    this.pintarPestanas();
    void this.consultar({ animar: true, scroll: 0 });
  }, 150);

  limpiarBusqueda(): void {
    const t = this.tab;
    this.$<HTMLInputElement>('.buscar input').value = '';
    this.$('.b-limpiar').classList.add('oculto');
    if (!t.busqueda) return;
    void api.cancelarBusqueda(t.id);
    t.busqueda = null;
    this.buscando = null;
    void this.recargar(false);
  }

  // ---------------------------------------------------------------- filtros y orden
  aplicarFiltro(f: Partial<Filtro>): void {
    Object.assign(this.tab.filtro, f);
    void this.consultar({ animar: true });
  }
  ordenar(k: Orden, asc?: boolean): void {
    const t = this.tab;
    const actual = t.busqueda ? (t.ordenBusqueda ?? 'relevancia') : t.orden;
    t.asc = asc ?? (actual === k ? !t.asc : k === 'nombre' || k === 'tipo');
    if (t.busqueda) t.ordenBusqueda = k === 'relevancia' ? null : k;
    else t.orden = k;
    void this.consultar();
  }
  agruparPor(modo: Agrupar): void {
    this.tab.agrupar = modo;
    bus.emit('disposicion', null);
    void this.consultar();
  }

  /** Sin argumento pasa a la siguiente: lista → cuadrícula → galería. */
  cambiarVista(vista?: Vista): void {
    this.tab.vista = vista ?? SIGUIENTE_VISTA[this.tab.vista];
    this.lista.fijar(this.entradas, { vista: this.tab.vista, animar: estado.ajustes.anim, grupos: this.grupos });
    this.pintarCabecera();
  }

  private pintarCabecera(): void {
    const t = this.tab;
    this.$('.cabecera').classList.toggle('oculto', t.vista !== 'lista');
    const b = this.$('.a-vista');
    b.textContent = ICONO_VISTA[SIGUIENTE_VISTA[t.vista]];
    b.title = `Ver como ${NOMBRE_VISTA[SIGUIENTE_VISTA[t.vista]]}`;
    $$('.cabecera span', this.el).forEach((s) => {
      s.classList.toggle('orden', s.dataset.k === t.orden);
      s.dataset.dir = t.asc ? '↑' : '↓';
    });
    const n = filtroActivo(t.filtro);
    const ins = this.$('.insignia');
    ins.textContent = String(n);
    ins.classList.toggle('oculto', !n);
  }

  private pintarChips(): void {
    const f = this.tab.filtro, chips: [string, Partial<Filtro>][] = [];
    if (f.tipos.length) chips.push([`Tipo: ${f.tipos.length} seleccionado${f.tipos.length > 1 ? 's' : ''}`, { tipos: [] }]);
    if (f.tam_min != null || f.tam_max != null)
      chips.push([`Tamaño: ${f.tam_min != null ? fmtTam(f.tam_min) : '0'} – ${f.tam_max != null ? fmtTam(f.tam_max) : '∞'}`, { tam_min: null, tam_max: null }]);
    if (f.desde != null || f.hasta != null)
      chips.push([`Modificado: ${f.desde ? new Date(f.desde).toLocaleDateString('es') : '…'} – ${f.hasta ? new Date(f.hasta).toLocaleDateString('es') : 'hoy'}`, { desde: null, hasta: null }]);
    if (f.texto) chips.push([`Nombre contiene «${f.texto}»`, { texto: '' }]);
    if (f.extensiones?.length) chips.push([`Extensión: ${f.extensiones.map((x) => '.' + x).join(', ')}`, { extensiones: [] }]);
    if (f.carpeta) chips.push([`En carpetas con «${f.carpeta}»`, { carpeta: '' }]);
    const c = this.$('.chips');
    c.innerHTML = chips.map(([t], i) => `<span class="chip" data-i="${i}">${escapar(t)}<button title="Quitar filtro">✕</button></span>`).join('') + (chips.length > 1 ? `<button class="chip-limpiar">Quitar todos</button>` : '');
    c.onclick = (e) => {
      const b = (e.target as HTMLElement).closest('.chip button,.chip-limpiar');
      if (!b) return;
      if (b.classList.contains('chip-limpiar')) this.aplicarFiltro(filtroVacio());
      else this.aplicarFiltro(chips[Number((b.parentElement as HTMLElement).dataset.i)][1]);
    };
  }

  pintarEstado(): void {
    const t = this.tab, n = this.entradas.length;
    let txt = `${n.toLocaleString('es')} elemento${n === 1 ? '' : 's'}`;
    if (filtroActivo(t.filtro) && n !== this.total) txt += ` de ${this.total.toLocaleString('es')}`;
    if (this.parcial) txt = `Cargando… ${txt}`;
    if (t.busqueda && this.buscando) txt = this.buscando.fin ? `${txt} encontrados` : `Buscando… ${this.buscando.n.toLocaleString('es')} encontrados`;
    this.$('.e-n').textContent = txt;
    const sel = [...t.sel].map((r) => this.entradas[this.indice.get(r)!]).filter(Boolean);
    const tot = sel.reduce((s, e) => s + (e.tamano ?? 0), 0);
    this.$('.e-sel').textContent = sel.length ? `${sel.length} seleccionado${sel.length === 1 ? '' : 's'}${tot ? ' · ' + fmtTam(tot) : ''}` : '';
    if (!n) this.lista.lienzo.innerHTML = `<div class="vacio">${t.busqueda ? (this.buscando?.fin ? 'Sin resultados' : 'Buscando…') : filtroActivo(t.filtro) ? 'Ningún elemento coincide con los filtros' : 'Esta carpeta está vacía'}</div>`;
    else this.lista.lienzo.querySelector(':scope > .vacio')?.remove();
  }

  // ---------------------------------------------------------------- filas
  private crearFila(e: Entrada): HTMLElement {
    const n = el('div', 'fila');
    n.dataset.r = e.ruta;
    // En la galería siempre hay miniaturas; en las otras vistas según los ajustes.
    const mini = (estado.ajustes.miniaturas || this.tab.vista === 'galeria') && tieneMiniatura(e);
    n.innerHTML = `<div class="nom">${mini ? `<img class="mini" loading="lazy" decoding="async" draggable="false" src="${escapar(urlMiniatura(e))}" alt="">` : `<span class="ic">${icono(e)}</span>`}<span class="t">${resaltar(e)}</span>${e.fragmento ? `<span class="frag">${resaltarFragmento(e.fragmento)}</span>` : ''}</div>
      <div class="col-m">${fmtFecha(e.modificado)}</div><div class="col-ti">${escapar(tipoLegible(e))}</div><div class="col-t"></div>`;
    const img = n.querySelector('img');
    if (img) img.onerror = () => img.replaceWith(el('span', 'ic', icono(e)));
    this.actualizarFila(n, e);
    return n;
  }

  /** Etiquetas de cada elemento visible (ruta → ids). */
  marcasFilas = new Map<string, number[]>();

  /** Cambiaron etiquetas o colecciones: repintar puntos, título y, en una colección, su contenido. */
  alCambiarMarcas(): void {
    if (esVirtual(this.ruta)) {
      this.pintarRuta();
      void this.consultar();
    } else void this.cargarMarcas();
    this.pintarPestanas();
  }

  private async cargarMarcas(): Promise<void> {
    if (!org.marcas.size) {
      if (this.marcasFilas.size) (this.marcasFilas.clear(), this.lista.refrescar());
      return;
    }
    const t = this.tab;
    try {
      const m = t.busqueda || esVirtual(t.ruta) ? await api.marcasDe(this.entradas.slice(0, 5000).map((e) => e.ruta)) : await api.marcasEn(t.ruta);
      if (t !== this.tab) return;
      this.marcasFilas = new Map(Object.entries(m));
      this.lista.refrescar();
    } catch {
      /* sin base de organización: no hay etiquetas que pintar */
    }
  }

  private actualizarFila(n: HTMLElement, e: Entrada): void {
    const t = this.tab;
    const cambio = this.git && !t.busqueda ? this.git.cambios[e.nombre] : undefined;
    let gb = n.querySelector<HTMLElement>('.git');
    if (cambio && cambio !== 'ignorado') {
      if (!gb) (gb = el('span', 'git')), n.querySelector('.nom')?.append(gb);
      gb.className = `git g-${cambio}`;
      gb.textContent = LETRA_GIT[cambio];
      gb.title = NOMBRE_CAMBIO[cambio];
    } else gb?.remove();
    n.classList.toggle('git-ignorado', cambio === 'ignorado');
    const ids = this.marcasFilas.get(e.ruta)?.filter((id) => org.marcas.get(id)?.clase === 'etiqueta') ?? [];
    let etq = n.querySelector<HTMLElement>('.etq');
    if (ids.length || etq) {
      if (!etq) (etq = el('span', 'etq')), n.querySelector('.nom .t')?.after(etq);
      etq.innerHTML = ids
        .map((id) => org.marcas.get(id)!)
        .map((m) => `<i class="punto" style="background:${escapar(m.color)}" title="${escapar(m.nombre)}"></i>`)
        .join('');
    }
    n.classList.toggle('sel', t.sel.has(e.ruta));
    n.classList.toggle('cortado', !!estado.portapapeles?.cortar && estado.portapapeles.rutas.includes(e.ruta));
    n.classList.toggle('oculto-arch', e.oculto);
    const c = n.querySelector('.col-t')!;
    const calc = e.es_dir && e.tamano == null && estado.ajustes.tamanosCarpetas && !t.busqueda;
    c.classList.toggle('calculando', calc);
    c.textContent = calc ? '' : fmtTam(e.tamano);
  }

  porRuta(r: string): Entrada | undefined {
    const i = this.indice.get(r);
    return i === undefined ? undefined : this.entradas[i];
  }
  seleccion(): string[] {
    return [...this.tab.sel];
  }
  seleccionadas(): Entrada[] {
    return this.seleccion().map((r) => this.porRuta(r)).filter((e): e is Entrada => !!e);
  }

  /** Selecciona un elemento por ruta y lo hace visible (p. ej. al venir de la paleta). */
  seleccionarRuta(ruta: string): void {
    const i = this.indice.get(ruta);
    if (i === undefined) return;
    this.seleccionar([ruta], ruta);
    this.lista.asegurarVisible(i);
    this.enfocarLista();
  }

  seleccionar(rutas: string[], ancla?: string): void {
    this.tab.sel = new Set(rutas);
    if (ancla !== undefined) this.tab.ancla = ancla;
    this.lista.refrescar();
    this.pintarEstado();
    bus.emit('seleccion', this);
  }

  private clicFila(ruta: string, ev: MouseEvent): void {
    const t = this.tab;
    if (ev.shiftKey && t.ancla && this.indice.has(t.ancla)) {
      const a = this.indice.get(t.ancla)!, b = this.indice.get(ruta)!;
      const rango = this.entradas.slice(Math.min(a, b), Math.max(a, b) + 1).map((e) => e.ruta);
      this.seleccionar(ev.ctrlKey ? [...new Set([...t.sel, ...rango])] : rango);
    } else if (ev.ctrlKey || ev.metaKey) {
      const s = new Set(t.sel);
      s.has(ruta) ? s.delete(ruta) : s.add(ruta);
      this.seleccionar([...s], ruta);
    } else this.seleccionar([ruta], ruta);
  }

  /** Mover el cursor con el teclado (flechas, Inicio, Fin, RePág, AvPág). */
  moverCursor(tecla: string, ampliar: boolean): void {
    const n = this.entradas.length;
    if (!n) return;
    const t = this.tab, cols = this.lista.cols;
    const actual = t.ancla && this.indice.has(t.ancla) ? this.indice.get(t.ancla)! : -1;
    const pagina = Math.max(1, Math.floor(this.lista.cont.clientHeight / 34)) * cols;
    const delta: Record<string, number> = { ArrowDown: cols, ArrowUp: -cols, ArrowRight: 1, ArrowLeft: -1, PageDown: pagina, PageUp: -pagina };
    let i = tecla === 'Home' ? 0 : tecla === 'End' ? n - 1 : actual < 0 ? 0 : actual + (delta[tecla] ?? 0);
    i = Math.max(0, Math.min(n - 1, i));
    const ruta = this.entradas[i].ruta;
    if (ampliar && actual >= 0) {
      const desde = t.sel.size ? Math.min(...[...t.sel].map((r) => this.indice.get(r) ?? i), i) : i;
      this.seleccionar(this.entradas.slice(Math.min(desde, i), Math.max(desde, i) + 1).map((e) => e.ruta));
      t.ancla = ruta;
    } else this.seleccionar([ruta], ruta);
    this.lista.asegurarVisible(i);
  }

  /** Selecciona el primer elemento cuyo nombre empieza por lo tecleado. */
  private tecleado = '';
  private tTecleo = 0;
  saltarA(letra: string): void {
    clearTimeout(this.tTecleo);
    this.tecleado += letra.toLowerCase();
    this.tTecleo = window.setTimeout(() => (this.tecleado = ''), 700);
    const i = this.entradas.findIndex((e) => e.nombre.toLowerCase().startsWith(this.tecleado));
    if (i >= 0) {
      this.seleccionar([this.entradas[i].ruta], this.entradas[i].ruta);
      this.lista.asegurarVisible(i);
    }
  }

  abrir(ruta: string, nuevaPestana = false): void {
    const e = this.porRuta(ruta);
    if (!e) return;
    // Una bóveda se abre con su contraseña en lugar de entrar en la carpeta (su contenido está cifrado).
    if (e.es_dir && e.nombre.endsWith('.boveda'))
      void api.esBoveda(ruta).then((si) => (si ? abrirBoveda(ruta) : nuevaPestana ? this.nuevaPestana(ruta, false) : this.ir(ruta)));
    else if (e.es_dir) void (nuevaPestana ? this.nuevaPestana(ruta, false) : this.ir(ruta));
    else api.abrir(ruta).catch((x) => aviso(String(x), true));
  }

  // ---------------------------------------------------------------- operaciones
  private async operar(fn: () => Promise<unknown>, ok: string | null, afectadas: string[]): Promise<void> {
    try {
      await fn();
      if (ok) aviso(ok);
    } catch (e) {
      aviso(String(e), true);
    }
    bus.emit('cambios', afectadas);
    bus.emit('historial', null);
  }

  copiar(cortar: boolean): void {
    if (!this.tab.sel.size) return;
    estado.portapapeles = { rutas: this.seleccion(), cortar };
    bus.emit('portapapeles', null);
    aviso(cortar ? 'Cortado: pega con Ctrl+V' : 'Copiado: pega con Ctrl+V');
  }

  /** Lanza una operación en segundo plano; el panel de tareas avisa y refresca al terminar. */
  private enCola(fn: () => Promise<number>): Promise<void> {
    return fn().then(
      () => undefined,
      (e) => aviso(String(e), true),
    );
  }

  pegar(destino = this.ruta): void {
    const p = estado.portapapeles;
    if (!p || this.tab.busqueda) return;
    void this.enCola(() => (p.cortar ? api.mover(p.rutas, destino) : api.copiar(p.rutas, destino)));
    if (p.cortar) {
      estado.portapapeles = null;
      bus.emit('portapapeles', null);
    }
  }

  eliminar(): void {
    const rutas = this.seleccion();
    if (!rutas.length) return;
    void this.enCola(() => api.eliminar(rutas));
  }

  /** Comprime la selección en un .zip junto a ella. */
  comprimir(): void {
    const rutas = this.seleccion();
    if (!rutas.length || this.tab.busqueda && new Set(rutas.map(padreDe)).size > 1) {
      if (rutas.length) aviso('Para comprimir juntos, los elementos deben estar en la misma carpeta', true);
      return;
    }
    void api.comprimir(rutas).then(
      ([, zip]) => aviso(`Comprimiendo en «${nombreDe(zip)}»…`),
      (e) => aviso(String(e), true),
    );
  }

  /** Extrae los .zip seleccionados, cada uno en una carpeta nueva junto a él. */
  extraer(): void {
    const rutas = this.seleccion().filter(esZip);
    if (!rutas.length) return aviso('Selecciona un archivo .zip para extraerlo', true);
    void api.extraer(rutas).catch((e) => aviso(String(e), true));
  }

  async nuevaCarpeta(): Promise<void> {
    if (this.tab.busqueda) return;
    const nombre = await pedirTexto('Nombre de la carpeta', 'Nueva carpeta');
    if (!nombre) return;
    await this.operar(() => api.crearCarpeta(this.ruta, nombre), null, [this.ruta]);
    const nueva = this.entradas.find((e) => e.nombre === nombre);
    if (nueva) this.seleccionar([nueva.ruta], nueva.ruta);
  }

  renombrar(): void {
    if (this.tab.sel.size > 1) return abrirRenombrado(this.seleccion());
    const [r] = this.seleccion();
    const e = r && this.porRuta(r);
    if (!e || this.tab.sel.size !== 1) return;
    this.lista.asegurarVisible(this.indice.get(r)!);
    requestAnimationFrame(() => {
      const n = this.lista.nodo(r);
      const t = n?.querySelector('.t');
      if (!n || !t) return;
      const inp = el('input', 'renombrar');
      inp.value = e.nombre;
      inp.spellcheck = false;
      t.replaceWith(inp);
      inp.focus();
      inp.setSelectionRange(0, e.es_dir || !e.nombre.includes('.') ? e.nombre.length : e.nombre.lastIndexOf('.'));
      let hecho = false;
      const fin = (ok: boolean) => {
        if (hecho) return;
        hecho = true;
        const v = inp.value.trim();
        inp.replaceWith(t);
        if (ok && v && v !== e.nombre)
          void this.operar(async () => {
            const nueva = await api.renombrar(r, v);
            this.tab.sel = new Set([nueva]);
            this.tab.ancla = nueva;
          }, null, [padreDe(r)]);
        this.lista.cont.focus();
      };
      inp.onkeydown = (ev) => {
        ev.stopPropagation();
        if (ev.key === 'Enter') fin(true);
        if (ev.key === 'Escape') fin(false);
      };
      inp.onblur = () => fin(true);
      inp.onpointerdown = (ev) => ev.stopPropagation();
      inp.ondblclick = (ev) => ev.stopPropagation();
    });
  }

  /** Mueve o copia rutas a un destino (arrastrar y soltar, también desde otras apps). */
  soltar(rutas: string[], destino: string, copiar: boolean): Promise<void> {
    return this.enCola(() => (copiar ? api.copiar(rutas, destino) : api.mover(rutas, destino)));
  }

  /** Otra operación cambió carpetas: recargar si esta pestaña muestra alguna. */
  alCambiar(carpetas: string[]): void {
    if (esVirtual(this.ruta)) return void this.consultar();
    const t = this.tab;
    if (t.busqueda) {
      if (carpetas.some((c) => dentroDe(c, t.ruta))) void this.consultar();
      return;
    }
    if (carpetas.some((c) => mismaRuta(c, t.ruta) || dentroDe(c, t.ruta))) void this.recargar();
  }

  menuFilas(x: number, y: number): void {
    const sel = this.seleccionadas();
    const una = sel.length === 1 ? sel[0] : null;
    const dirs = sel.filter((e) => e.es_dir);
    const items: ItemMenu[] = [
      { texto: 'Abrir', icono: '↗', atajo: 'Intro', accion: () => sel.forEach((e) => this.abrir(e.ruta, sel.length > 1)) },
    ];
    const sistema = opcionesSistema(sel.map((e) => e.ruta), una ? una.es_dir : null, x, y);
    items.push(...sistema.arriba);
    if (dirs.length) {
      items.push({ texto: 'Abrir en nueva pestaña', icono: '⧉', accion: () => dirs.forEach((d) => void this.nuevaPestana(d.ruta, false)) });
      items.push({ texto: 'Abrir en vista dividida', icono: '◫', accion: () => bus.emit('dividir', { panel: this, ruta: dirs[0].ruta }) });
      items.push({ texto: 'Mapa de uso de disco', icono: '◩', accion: () => void abrirMapaUso(dirs[0].ruta) });
      items.push({ texto: 'Abrir en ventana nueva', icono: '⧠', accion: () => dirs.forEach((d) => void api.nuevaVentana(d.ruta)) });
      items.push({ texto: 'Fijar en el lateral', icono: '📌', accion: () => fijar(dirs.map((d) => d.ruta)) });
    }
    if (this.tab.busqueda && una) items.push({ texto: 'Abrir ubicación', icono: '📂', accion: () => void this.ir(padreDe(una.ruta)) });
    items.push('-', { texto: 'Copiar', icono: '⧉', atajo: atajoDe('copiar'), accion: () => this.copiar(false) }, { texto: 'Cortar', icono: '✂', atajo: atajoDe('cortar'), accion: () => this.copiar(true) });
    if (una?.es_dir && estado.portapapeles) items.push({ texto: 'Pegar dentro', icono: '📋', accion: () => this.pegar(una.ruta) });
    const zips = sel.filter((e) => !e.es_dir && esZip(e.ruta));
    if (zips.length) items.push({ texto: zips.length === 1 ? 'Extraer aquí' : `Extraer ${zips.length} archivos aquí`, icono: '📤', atajo: atajoDe('extraer'), accion: () => this.extraer() });
    items.push({ texto: una ? `Comprimir «${una.nombre}» en .zip` : `Comprimir ${sel.length} elementos en .zip`, icono: '🗜', atajo: atajoDe('comprimir'), accion: () => this.comprimir() });
    if (una) items.push({ texto: 'Renombrar', icono: '✎', atajo: atajoDe('renombrar'), accion: () => this.renombrar() });
    else if (sel.length > 1) items.push({ texto: `Renombrar ${sel.length} elementos…`, icono: '✎', atajo: atajoDe('renombrar'), accion: () => abrirRenombrado(sel.map((e) => e.ruta)) });
    items.push('-', ...sistema.abajo);
    items.push('-', { texto: 'Abrir en mi editor', icono: '✎', atajo: atajoDe('editor'), accion: () => void abrirEnEditor(sel.map((e) => e.ruta)) });
    const cambio = una && !una.es_dir && this.git && !this.tab.busqueda ? this.git.cambios[una.nombre] : undefined;
    if (una && cambio && cambio !== 'ignorado') items.push({ texto: 'Ver cambios (Git)…', icono: '±', accion: () => abrirDiff(una.ruta) });
    if (una?.es_dir) items.push({ texto: 'Abrir terminal aquí', icono: '>_', accion: () => abrirTerminal(una.ruta) });
    if (una && !una.es_dir && carpetaVersionada(una.ruta)) items.push({ texto: 'Versiones anteriores…', icono: '🕘', accion: () => abrirVersiones(una.ruta) });
    if (!esVirtual(this.ruta)) {
      const rutas = sel.map((e) => e.ruta);
      for (const b of bovedasConocidas().filter((b) => !rutas.includes(b)).slice(0, 3))
        items.push({ texto: `Cifrar en «${nombreDe(b).replace(/\.boveda$/, '')}»…`, icono: '🔒', accion: () => abrirBoveda(b, rutas) });
      items.push({ texto: 'Cifrar en una bóveda nueva…', icono: '🔐', accion: () => crearBoveda(this.ruta, rutas) });
    }
    const extras = accionesDePlugins(sel, this.ruta);
    if (extras.length) items.push('-', ...extras);
    if (estadoIa()?.activada && !esVirtual(this.ruta)) {
      items.push('-');
      if (una?.es_dir) items.push({ texto: 'Preguntar a Claude sobre esta carpeta…', icono: '✦', accion: () => preguntarIa(una.ruta) });
      if (una && !una.es_dir) items.push({ texto: 'Resumir con Claude…', icono: '✦', accion: () => resumirIa(una.ruta) });
      if (!this.tab.busqueda) items.push({ texto: 'Proponer nombres con Claude…', icono: '✦', accion: () => nombresIa(sel.map((e) => e.ruta)) });
    }
    items.push('-', { texto: 'Etiquetas y colecciones…', icono: '🏷', accion: () => abrirEtiquetar(x, y, sel.map((e) => e.ruta), this.marcasFilas) });
    const coleccion = esVirtual(this.ruta) ? org.marcas.get(idDeRuta(this.ruta)) : undefined;
    if (coleccion)
      items.push({
        texto: `Quitar de «${coleccion.nombre}»`,
        icono: '✕',
        accion: () => void api.marcar(sel.map((e) => e.ruta), coleccion.id, false).then(() => bus.emit('marcas', null)),
      });
    items.push('-', { texto: 'Eliminar', icono: '🗑', atajo: atajoDe('eliminar'), peligro: true, accion: () => this.eliminar() });
    if (una) items.push('-', itemPropiedades(una.ruta));
    menu(x, y, items);
  }

  menuFondo(x: number, y: number): void {
    const h = historial();
    const deshacerItems: ItemMenu[] = [
      ...(h.deshacer ? [{ texto: `Deshacer ${h.deshacer}`, icono: '↶', atajo: atajoDe('deshacer'), accion: () => void deshacer() }] : []),
      ...(h.rehacer ? [{ texto: `Rehacer ${h.rehacer}`, icono: '↷', atajo: atajoDe('rehacer'), accion: () => void rehacer() }] : []),
    ];
    menu(x, y, [
      ...deshacerItems,
      ...(deshacerItems.length ? (['-'] as ItemMenu[]) : []),
      { texto: 'Nueva carpeta', icono: '＋', atajo: atajoDe('nuevaCarpeta'), accion: () => void this.nuevaCarpeta() },
      { texto: 'Pegar', icono: '📋', atajo: atajoDe('pegar'), accion: () => this.pegar() },
      '-',
      ...(['lista', 'cuadricula', 'galeria'] as Vista[])
        .filter((v) => v !== this.tab.vista)
        .map((v) => ({ texto: `Ver como ${NOMBRE_VISTA[v]}`, icono: ICONO_VISTA[v], accion: () => this.cambiarVista(v) })),
      { texto: 'Filtrar y ordenar…', icono: '⚲', accion: () => abrirFiltros(this, this.$('.a-filtros')) },
      { texto: 'Fijar esta carpeta en el lateral', icono: '📌', accion: () => fijar([this.ruta]) },
      { texto: 'Mapa de uso de disco', icono: '◩', atajo: atajoDe('mapa'), accion: () => void abrirMapaUso(this.ruta) },
      { texto: 'Buscar duplicados aquí…', icono: '⧉', accion: () => abrirDuplicados(this.ruta) },
      { texto: 'Reglas para esta carpeta…', icono: '⚙', accion: () => abrirReglas(this.ruta) },
      ...(estadoIa()?.activada && !esVirtual(this.ruta)
        ? ([
            '-',
            { texto: 'Preguntar a Claude sobre esta carpeta…', icono: '✦', accion: () => preguntarIa(this.ruta) },
            { texto: 'Organizar con Claude…', icono: '✦', accion: () => organizarIa(this.ruta) },
          ] as ItemMenu[])
        : []),
      '-',
      { texto: 'Abrir en mi editor', icono: '✎', atajo: atajoDe('editor'), accion: () => void abrirEnEditor([this.ruta]) },
      { texto: 'Abrir terminal aquí', icono: '>_', atajo: atajoDe('terminal'), accion: () => abrirTerminal(this.ruta) },
      { texto: 'Limpiar proyectos…', icono: '🧹', accion: () => abrirLimpieza(this.ruta) },
      '-',
      { texto: 'Historial de versiones…', icono: '🕘', accion: () => abrirHistorialCarpeta(this.ruta) },
      { texto: 'Nueva bóveda cifrada…', icono: '🔐', accion: () => crearBoveda(this.ruta) },
      { texto: 'Sincronizar con otra unidad…', icono: '⇄', accion: () => abrirSincronizacion(this.ruta) },
      { texto: 'Actualizar', icono: '⟳', atajo: atajoDe('recargar'), accion: () => void this.recargar() },
      ...(esVirtual(this.ruta) ? [] : (['-', itemCopiarRuta([this.ruta]), itemPropiedades(this.ruta)] as ItemMenu[])),
    ]);
  }

  // ---------------------------------------------------------------- eventos del DOM
  private eventos(): void {
    const ar = this.lista.cont;
    this.el.addEventListener('pointerdown', () => activar(this), true);

    this.$('.mas').onclick = () => void this.nuevaPestana();
    this.$('.e-git').onclick = (e) => menuRama(this, e.clientX, e.clientY);
    this.$('.e-proy').onclick = () => abrirLimpieza(this.ruta, this.proyecto);
    const tira = this.$('.pestanas');
    tira.addEventListener('pointerdown', (e) => {
      const p = (e.target as HTMLElement).closest<HTMLElement>('.pestana');
      if (!p || e.button !== 0 || (e.target as HTMLElement).closest('.x')) return;
      const i = Number(p.dataset.i);
      if (i !== this.activa) void this.activarPestana(i);
      iniciarArrastrePestana(e, this, i);
    });
    tira.onclick = (e) => {
      const x = (e.target as HTMLElement).closest<HTMLElement>('[data-cerrar]');
      if (x) this.cerrarPestana(Number(x.dataset.cerrar));
    };
    tira.onauxclick = (e) => {
      const p = (e.target as HTMLElement).closest<HTMLElement>('.pestana');
      if (p && e.button === 1) this.cerrarPestana(Number(p.dataset.i));
    };
    tira.onmousedown = (e) => e.button === 1 && e.preventDefault();
    tira.oncontextmenu = (e) => {
      const p = (e.target as HTMLElement).closest<HTMLElement>('.pestana');
      if (!p) return;
      e.preventDefault();
      const i = Number(p.dataset.i), t = this.pestanas[i];
      menu(e.clientX, e.clientY, [
        { texto: 'Duplicar pestaña', icono: '⧉', accion: () => void this.nuevaPestana(t.ruta) },
        { texto: 'Dividir a la derecha', icono: '◫', accion: () => bus.emit('dividir', { panel: this, ruta: t.ruta }) },
        { texto: 'Mover a ventana nueva', icono: '⧠', accion: () => bus.emit('aVentana', { panel: this, indice: i }) },
        { texto: 'Fijar carpeta en el lateral', icono: '📌', accion: () => fijar([t.ruta]) },
        '-',
        { texto: 'Cerrar las demás', icono: '✕', accion: () => { this.pestanas = [t]; this.activa = 0; void this.activarPestana(0); } },
        { texto: 'Cerrar', icono: '✕', atajo: atajoDe('cerrarPestana'), accion: () => this.cerrarPestana(i) },
      ]);
    };

    this.$('.b-atras').onclick = () => this.atras();
    this.$('.b-adelante').onclick = () => this.adelante();
    this.$('.b-arriba').onclick = () => void this.arriba();
    this.$('.b-recargar').onclick = () => void this.recargar();

    const ruta = this.$('.ruta'), ri = this.$<HTMLInputElement>('.ruta-input');
    ruta.onclick = (e) => {
      const m = (e.target as HTMLElement).closest<HTMLElement>('.mig');
      if (m) return void this.ir(m.dataset.r!);
      this.editarRuta();
    };
    const cerrarRuta = () => {
      ri.classList.add('oculto');
      ruta.classList.remove('oculto');
    };
    ri.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') {
        const v = ri.value.trim();
        cerrarRuta();
        if (v) void this.ir(v.replace(/^"|"$/g, ''));
      }
      if (e.key === 'Escape') cerrarRuta();
    };
    ri.onblur = cerrarRuta;

    const bc = this.$('.b-contenido');
    bc.onclick = (e) => {
      e.preventDefault();
      this.tab.enContenido = !this.tab.enContenido;
      bc.classList.toggle('on', this.tab.enContenido);
      this.$<HTMLInputElement>('.buscar input').placeholder = this.tab.enContenido ? 'Buscar dentro de los archivos…' : 'Buscar en subcarpetas…';
      if (this.tab.busqueda) this.buscar(this.tab.busqueda);
    };
    const bi = this.$<HTMLInputElement>('.buscar input');
    bi.oninput = () => {
      this.$('.b-limpiar').classList.toggle('oculto', !bi.value);
      this.buscar(bi.value);
    };
    bi.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') {
        this.limpiarBusqueda();
        ar.focus();
      }
      if (e.key === 'ArrowDown') {
        ar.focus();
        this.moverCursor('Home', false);
      }
    };
    this.$('.b-limpiar').onclick = () => this.limpiarBusqueda();

    this.$('.a-nueva').onclick = () => void this.nuevaCarpeta();
    this.$('.a-copiar').onclick = () => this.copiar(false);
    this.$('.a-cortar').onclick = () => this.copiar(true);
    this.$('.a-pegar').onclick = () => this.pegar();
    this.$('.a-renombrar').onclick = () => this.renombrar();
    this.$('.a-eliminar').onclick = () => this.eliminar();
    this.$('.a-vista').onclick = () => this.cambiarVista();
    this.$('.a-filtros').onclick = (e) => abrirFiltros(this, e.currentTarget as HTMLElement);
    this.$('.cabecera').onclick = (e) => {
      const k = (e.target as HTMLElement).dataset.k as Orden | undefined;
      if (k) this.ordenar(k);
    };

    ar.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      const destino = e.target as HTMLElement;
      const f = destino.closest<HTMLElement>('.fila');
      // Desde un espacio libre se selecciona con un rectángulo. En la vista de lista también desde
      // las columnas de fecha, tipo y tamaño o el hueco tras el nombre, como en el Explorador.
      const libre = !f || (this.tab.vista === 'lista' && !destino.closest('.ic, .mini, .t, .frag, .etq, .git'));
      if (libre) {
        if (destino !== ar && !ar.contains(destino)) return;
        if (e.offsetX > ar.clientWidth && destino === ar) return; // barra de desplazamiento
        return iniciarLazo(e, {
          cont: ar,
          lienzo: this.lista.lienzo,
          enRectangulo: (x0, y0, x1, y1) => this.lista.enRectangulo(x0, y0, x1, y1),
          rutaDe: (i) => this.entradas[i]?.ruta,
          seleccionActual: () => this.tab.sel,
          seleccionar: (rutas, ancla) => this.seleccionar(rutas, ancla),
          alTerminar: () => (this.suprimirClic = true),
        });
      }
      if (!f) return;
      const r = f.dataset.r!;
      // Al empezar a arrastrar algo no seleccionado, se arrastra solo eso.
      if (!this.tab.sel.has(r) && !e.ctrlKey && !e.shiftKey) this.seleccionar([r], r);
      iniciarArrastreArchivos(e, this, () => this.seleccion(), () => (this.suprimirClic = true));
    });
    ar.onclick = (e) => {
      if (this.suprimirClic) return void (this.suprimirClic = false);
      const f = (e.target as HTMLElement).closest<HTMLElement>('.fila');
      if (f) this.clicFila(f.dataset.r!, e);
      else if (!e.ctrlKey) this.seleccionar([]);
    };
    ar.ondblclick = (e) => {
      const f = (e.target as HTMLElement).closest<HTMLElement>('.fila');
      if (f) this.abrir(f.dataset.r!);
    };
    ar.onauxclick = (e) => {
      const f = (e.target as HTMLElement).closest<HTMLElement>('.fila');
      if (f && e.button === 1 && this.porRuta(f.dataset.r!)?.es_dir) void this.nuevaPestana(f.dataset.r!, false);
    };
    ar.oncontextmenu = (e) => {
      e.preventDefault();
      const f = (e.target as HTMLElement).closest<HTMLElement>('.fila');
      if (f) {
        if (!this.tab.sel.has(f.dataset.r!)) this.seleccionar([f.dataset.r!], f.dataset.r!);
        this.menuFilas(e.clientX, e.clientY);
      } else this.menuFondo(e.clientX, e.clientY);
    };
  }

  editarRuta(): void {
    const ruta = this.$('.ruta'), ri = this.$<HTMLInputElement>('.ruta-input');
    ruta.classList.add('oculto');
    ri.classList.remove('oculto');
    ri.value = this.ruta;
    ri.focus();
    ri.select();
  }
  enfocarBusqueda(): void {
    this.$<HTMLInputElement>('.buscar input').focus();
  }
  enfocarLista(): void {
    this.lista.cont.focus({ preventScroll: true });
  }
  refrescarFilas(): void {
    this.lista.refrescar();
  }
  /** Vuelve a crear las filas (p. ej. al activar o desactivar miniaturas). */
  repintar(): void {
    this.lista.fijar(this.entradas, { vista: this.tab.vista, animar: true, grupos: this.grupos });
  }
}
