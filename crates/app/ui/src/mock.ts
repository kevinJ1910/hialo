// Sistema de archivos simulado para desarrollar y probar la interfaz en un navegador, sin Tauri.
import type { Consulta, Entrada, Listado, Tipo, VistaUso } from './tipos';

const EXT_TIPO: Record<string, Tipo> = {
  png: 'imagen', jpg: 'imagen', jpeg: 'imagen', svg: 'imagen', mp4: 'video', mkv: 'video', mp3: 'audio', flac: 'audio',
  pdf: 'documento', txt: 'documento', md: 'documento', docx: 'documento', xlsx: 'documento', zip: 'comprimido', rar: 'comprimido',
  rs: 'codigo', ts: 'codigo', json: 'codigo', exe: 'ejecutable',
};

interface Nodo { dir: boolean; tamano: number; mod: number; hijos?: Map<string, Nodo> }
const ahora = Date.now();
const dia = 86_400_000;
let semilla = 7;
const azar = () => ((semilla = (semilla * 16807) % 2147483647) / 2147483647);

function carpeta(hijos: Record<string, Nodo>): Nodo {
  return { dir: true, tamano: 0, mod: ahora - azar() * 400 * dia, hijos: new Map(Object.entries(hijos)) };
}
const archivo = (tamano: number, dias = azar() * 500): Nodo => ({ dir: false, tamano, mod: ahora - dias * dia });

function muchas(n: number): Record<string, Nodo> {
  const r: Record<string, Nodo> = {};
  for (let i = 1; i <= n; i++) r[`foto_${i}.jpg`] = archivo(Math.round(5e5 + azar() * 6e6));
  return r;
}

const raiz = carpeta({
  Usuarios: carpeta({
    usuario: carpeta({
      Escritorio: carpeta({ 'presentación.pptx': archivo(4.2e6), 'notas.txt': archivo(1300, 0.2) }),
      Descargas: carpeta({
        'instalador.exe': archivo(8.6e7, 1), 'atardecer.png': archivo(8.1e5, 3), 'montaña.jpg': archivo(2.2e6, 12), 'informe.pdf': archivo(2.4e6, 40),
        'video.mp4': archivo(4.4e8, 90), 'app.zip': archivo(7.7e7, 200), 'notas.txt': archivo(1200, 0.1), '.oculto': archivo(10), 'LÉEME.md': archivo(2100, 2),
        Proyectos: carpeta({
          hialo: carpeta({ 'main.rs': archivo(4000), 'Cargo.toml': archivo(500), src: carpeta({ 'lib.rs': archivo(9000) }), target: carpeta({ 'CACHEDIR.TAG': archivo(177), debug: carpeta({ 'hialo.exe': archivo(3.1e8) }) }) }),
          web: carpeta({ 'index.ts': archivo(2000), 'package.json': archivo(600), node_modules: carpeta({ vite: carpeta({ 'index.js': archivo(1.8e8) }) }) }),
        }),
        Música: carpeta({ 'canción.mp3': archivo(6.1e6), 'álbum.flac': archivo(3.4e7) }),
      }),
      Documentos: carpeta({ 'tesis.docx': archivo(1.5e6), 'datos.xlsx': archivo(8e5), Facturas: carpeta({ 'enero.pdf': archivo(2e5), 'febrero.pdf': archivo(2.2e5) }) }),
      Imágenes: carpeta(muchas(2000)),
      Música: carpeta({}),
      Vídeos: carpeta({ 'viaje.mkv': archivo(2.3e9) }),
    }),
  }),
  'Archivos de programa': carpeta({ Hialo: carpeta({ 'hialo.exe': archivo(1.2e7) }) }),
});

const S = '\\';

/** Árbol de uso de disco simulado (mismo podado que en Rust: 2 niveles, «Otros» bajo el 0,05 % de cada carpeta). */
function vistaUso(ruta: string, nombre: string, n: Nodo, prof: number, nivel = 0): VistaUso {
  const minimo = tamanoRec(n) * 0.0005, maximo = [150, 60, 20][Math.min(nivel, 2)];
  const hijos: VistaUso[] = [];
  if (n.dir && prof > 0) {
    let otros = 0, k = 0;
    const v = [...n.hijos!.entries()].map(([nom, h]) => [nom, h, tamanoRec(h)] as const).sort((a, b) => b[2] - a[2]);
    for (const [nom, h, t] of v) {
      if (t >= Math.max(minimo, 1) && hijos.length < maximo) hijos.push(vistaUso(unir(ruta, nom), nom, h, prof - 1, nivel + 1));
      else (otros += t), k++;
    }
    if (otros) hijos.push({ nombre: `Otros (${k})`, ruta: '', tamano: otros, archivos: k, es_dir: false, agrupado: true, hijos: [] });
  }
  const cuenta = (x: Nodo): number => (x.dir ? [...x.hijos!.values()].reduce((s, h) => s + cuenta(h), 0) : 1);
  return { nombre, ruta, tamano: tamanoRec(n), archivos: cuenta(n), es_dir: n.dir, agrupado: false, hijos };
}
const partes = (r: string) => r.replace(/^C:\\?/i, '').split(/[\\/]/).filter(Boolean);
function nodo(r: string): Nodo | undefined {
  let n: Nodo | undefined = raiz;
  for (const p of partes(r)) n = n?.hijos?.get(p);
  return n;
}
const unir = (d: string, n: string) => (d.endsWith(S) ? d + n : d + S + n);
const tamanoRec = (n: Nodo): number => (n.dir ? [...n.hijos!.values()].reduce((s, h) => s + tamanoRec(h), 0) : n.tamano);

function entrada(ruta: string, nombre: string, n: Nodo, tamanos: Map<string, number>): Entrada {
  const ext = n.dir || !nombre.includes('.') ? '' : nombre.split('.').pop()!.toLowerCase();
  return {
    nombre, ruta, es_dir: n.dir, tamano: n.dir ? (tamanos.get(ruta) ?? null) : n.tamano, modificado: n.mod, extension: ext,
    tipo: n.dir ? 'carpeta' : (EXT_TIPO[ext] ?? 'otro'), oculto: nombre.startsWith('.'),
  };
}

function ordenar(v: Entrada[], c: Consulta): Entrada[] {
  const col = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
  return v.sort((a, b) => {
    if (a.es_dir !== b.es_dir) return a.es_dir ? -1 : 1;
    const k = c.orden === 'nombre' ? 0 : c.orden === 'modificado' ? a.modificado - b.modificado : c.orden === 'tamano' ? (a.tamano ?? -1) - (b.tamano ?? -1) : a.tipo.localeCompare(b.tipo);
    const o = k || col.compare(a.nombre, b.nombre);
    return c.asc ? o : -o;
  });
}

function filtrar(v: Entrada[], c: Consulta): Entrada[] {
  const f = c.filtro, t = f.texto.toLowerCase();
  return v.filter((e) => {
    if (f.tipos.length && !f.tipos.includes(e.tipo)) return false;
    if (f.tam_min != null || f.tam_max != null) {
      if (e.tamano == null) return false;
      if ((f.tam_min != null && e.tamano < f.tam_min) || (f.tam_max != null && e.tamano > f.tam_max)) return false;
    }
    if ((f.desde != null && e.modificado < f.desde) || (f.hasta != null && e.modificado > f.hasta)) return false;
    if (f.extensiones?.length && !f.extensiones.includes(e.extension)) return false;
    if (f.carpeta && !e.ruta.toLowerCase().slice(0, e.ruta.length - e.nombre.length).includes(f.carpeta.toLowerCase())) return false;
    return !t || e.nombre.toLowerCase().includes(t);
  });
}

class Simulacion {
  private oyentes = new Map<string, ((d: unknown) => void)[]>();
  private tamanos = new Map<string, number>();
  private busquedas = new Map<string, Entrada[]>();
  private imagenes = new Map<string, string>();
  // Historial simulado: fotos completas del árbol antes y después de cada operación.
  private hecho: { desc: string; carpetas: string[]; antes: Map<string, Nodo>; despues: Map<string, Nodo> }[] = [];
  private deshecho: typeof this.hecho = [];
  private idTarea = 1;

  private anotar(desc: string, carpetas: string[], fn: () => void): void {
    const antes = structuredClone(raiz.hijos!);
    fn();
    this.hecho.push({ desc, carpetas, antes, despues: structuredClone(raiz.hijos!) });
    this.deshecho = [];
    this.tamanos.clear();
  }

  /** Simula una tarea en segundo plano con progreso. */
  private tarea(tipo: 'copiar' | 'mover' | 'eliminar' | 'comprimir' | 'extraer', n: number, carpetas: string[], fn: () => void): number {
    const id = this.idTarea++;
    const base = { id, tipo, elementos: n, error: null, carpetas: [] as string[] };
    const total = 3e8;
    this.emitir('tarea', { ...base, fase: 'en_curso', avance: { hechos: 0, total, actual: '' } });
    let paso = 0;
    const t = setInterval(() => {
      paso++;
      if (paso < 4) return this.emitir('tarea', { ...base, fase: 'en_curso', avance: { hechos: (total * paso) / 4, total, actual: '' } });
      clearInterval(t);
      fn();
      this.emitir('tarea', { ...base, fase: 'terminada', avance: { hechos: total, total, actual: '' }, carpetas });
    }, 180);
    return id;
  }

  escuchar(ev: string, fn: (d: unknown) => void) {
    this.oyentes.set(ev, [...(this.oyentes.get(ev) ?? []), fn]);
  }
  private emitir(ev: string, d: unknown) {
    this.oyentes.get(ev)?.forEach((f) => f(d));
  }

  imagen(ruta: string): string {
    let u = this.imagenes.get(ruta);
    if (u) return u;
    const c = document.createElement('canvas');
    c.width = 240; c.height = 170;
    const g = c.getContext('2d')!;
    const h = [...ruta].reduce((s, ch) => s + ch.charCodeAt(0), 0) % 360;
    const gr = g.createLinearGradient(0, 0, 240, 170);
    gr.addColorStop(0, `hsl(${h},75%,62%)`); gr.addColorStop(1, `hsl(${(h + 70) % 360},65%,34%)`);
    g.fillStyle = gr; g.fillRect(0, 0, 240, 170);
    g.fillStyle = 'rgba(255,255,255,.4)'; g.beginPath(); g.arc(170, 55, 26, 0, 7); g.fill();
    g.fillStyle = 'rgba(0,0,0,.25)'; g.beginPath(); g.moveTo(0, 170); g.lineTo(90, 80); g.lineTo(170, 170); g.fill();
    u = c.toDataURL('image/jpeg', 0.8);
    this.imagenes.set(ruta, u);
    return u;
  }

  private copiarOMover(cmd: string, a: Record<string, any>): void {
    const dest = nodo(a.destino);
    for (const r of a.origenes as string[]) {
      const p = partes(r), nombre = p.pop()!, padre = nodo('C:\\' + p.join(S)), n = padre?.hijos?.get(nombre);
      if (!n || !dest?.hijos) continue;
      let final = nombre;
      if (dest.hijos.has(final)) {
        if (cmd === 'mover' && padre === dest) continue;
        const [b, e] = nombre.includes('.') ? [nombre.slice(0, nombre.lastIndexOf('.')), nombre.slice(nombre.lastIndexOf('.'))] : [nombre, ''];
        for (let i = 1; dest.hijos.has(final); i++) final = `${b} (copia${i > 1 ? ' ' + i : ''})${e}`;
      }
      dest.hijos.set(final, cmd === 'copiar' ? structuredClone(n) : n);
      if (cmd === 'mover') padre!.hijos!.delete(nombre);
    }
  }

  usoRaiz = '';
  // Organización simulada (en memoria).
  marcasSim = new Map<number, { id: number; nombre: string; color: string; clase: string; rutas: Set<string> }>();
  sigMarca = 1;
  espaciosSim = new Map<string, { nombre: string; datos: string; actualizado: number }>();
  reglasSim = new Map<string, unknown>();

  private mapaMarcas(filtro: (r: string) => boolean): Record<string, number[]> {
    const m: Record<string, number[]> = {};
    for (const x of this.marcasSim.values()) for (const r of x.rutas) if (filtro(r)) (m[r] ??= []).push(x.id);
    return m;
  }

  ultimoEditor: string[] = [];
  // Fase 6: versiones, bóvedas y sincronización simuladas (sin cifrado real: solo para la interfaz).
  versionadas = new Map<string, { dias: number; max_bytes: number }>();
  versionesSim: { id: number; ruta: string; tamano: number; modificado: number; guardado: number; texto: string }[] = [];
  sigVersion = 1;
  bovedasSim = new Map<string, { contrasena: string; abierta: boolean; elementos: { id: string; ruta: string; tamano: number; modificado: number; agregado: number; eliminado: number | null }[] }>();
  perfilesSync = new Map<string, unknown>();
  private contenidoBoveda(ruta: string) {
    const b = this.bovedasSim.get(ruta);
    if (!b?.abierta) throw 'La bóveda está bloqueada';
    return { elementos: b.elementos.filter((e) => e.eliminado == null), papelera: b.elementos.filter((e) => e.eliminado != null) };
  }
  pluginsSim: any[] = [];
  // Fase 7: IA simulada (sin red). Respuestas fijas que usan los nombres reales de la carpeta.
  iaSim = { activada: false, tiene_clave: false, carpetas: [] as string[], limite_mensual_usd: 5, gastado_mes_usd: 0, peticiones_mes: 0, modelo: 'claude-opus-5-5' };
  enviosIa = new Map<number, any>();
  sigEnvioIa = 1;
  sigTerminal = 0;
  terminales = new Map<number, { salida: (d: Uint8Array) => void; carpeta: string }>();
  config: Record<string, any> = { herramientas: { editor: '', argumentos: ['{ruta}'], terminal: '', seguir_carpeta: true } };
  private ecoTerminal(id: number, texto: string): void {
    this.terminales.get(id)?.salida(new TextEncoder().encode(texto));
  }

  async invocar(cmd: string, a: Record<string, any>): Promise<unknown> {
    await new Promise((r) => setTimeout(r, 15));
    switch (cmd) {
      case 'consultar': {
        const c = a.consulta as Consulta;
        let base: Entrada[];
        if (c.origen.tipo === 'carpeta') {
          const n = nodo(c.origen.ruta);
          if (!n?.dir) throw `No se encontró la carpeta «${c.origen.ruta}»`;
          const ruta = c.origen.ruta;
          base = [...n.hijos!].map(([k, h]) => entrada(unir(ruta, k), k, h, this.tamanos));
        } else if (c.origen.tipo === 'rutas') {
          base = c.origen.rutas.flatMap((r) => { const n = nodo(r); return n ? [entrada(r, partes(r).pop() ?? r, n, this.tamanos)] : []; });
        } else base = (this.busquedas.get(c.origen.canal) ?? []).map((e) => (e.es_dir ? { ...e, tamano: this.tamanos.get(e.ruta) ?? null } : e));
        const vis = base.filter((e) => c.ocultos || !e.oculto);
        return { entradas: ordenar(filtrar(vis, c), c), total: vis.length, parcial: false } satisfies Listado;
      }
      case 'calcular_tamanos':
        (a.rutas as string[]).forEach((r, i) =>
          setTimeout(() => {
            const n = nodo(r);
            if (!n) return;
            this.tamanos.set(r, tamanoRec(n));
            this.emitir('tamano-carpeta', { canal: a.canal, ruta: r, tamano: this.tamanos.get(r) });
          }, 150 + i * 60),
        );
        return;
      case 'buscar': {
        const res: Entrada[] = [];
        const q = String(a.texto).toLowerCase();
        const rec = (ruta: string, n: Nodo) =>
          n.hijos?.forEach((h, k) => {
            const r = unir(ruta, k);
            const pos = k.toLowerCase().indexOf(q);
            if (pos >= 0) res.push({ ...entrada(r, k, h, this.tamanos), coincide: [...q].map((_, i) => pos + i) });
            rec(r, h);
          });
        if (a.contenido) {
          // Simulación: los .txt y .md «contienen» su propio nombre.
          rec(a.ruta, nodo(a.ruta) ?? raiz);
          res.forEach((e) => (e.fragmento = { texto: `… aquí aparece ${a.texto} dentro del archivo …`, resaltado: [[15, 15 + String(a.texto).length]] }));
        } else rec(a.ruta, nodo(a.ruta) ?? raiz);
        this.busquedas.set(a.canal, res);
        setTimeout(() => this.emitir('busqueda', { canal: a.canal, encontrados: res.length, fin: true }), 120);
        return;
      }
      case 'cancelar_busqueda': this.busquedas.delete(a.canal); return;
      case 'cancelar_tamanos': return;
      case 'unidades': return [{ nombre: 'Disco local (C:)', punto_montaje: 'C:\\', total: 5e11, libre: 2.1e11 }, { nombre: 'Datos (D:)', punto_montaje: 'D:\\', total: 1e12, libre: 9e11 }];
      case 'accesos_rapidos': {
        const h = 'C:\\Usuarios\\usuario';
        return [['Inicio', '', 'home'], ['Escritorio', 'Escritorio', 'desktop'], ['Descargas', 'Descargas', 'download'], ['Documentos', 'Documentos', 'document'], ['Imágenes', 'Imágenes', 'image'], ['Música', 'Música', 'music'], ['Vídeos', 'Vídeos', 'video']]
          .map(([nombre, sub, icono]) => ({ nombre, ruta: sub ? unir(h, sub) : h, icono }));
      }
      case 'carpeta_padre': { const p = partes(a.ruta); return p.length ? 'C:\\' + p.slice(0, -1).join(S) : null; }
      case 'info': { const n = nodo(a.ruta); return n ? entrada(a.ruta, partes(a.ruta).pop() ?? 'C:', n, this.tamanos) : null; }
      case 'previa': {
        if (/\.docx$/i.test(a.ruta))
          return { tipo: 'word', lenguaje: 'Word', truncado: false, html: '<h1>Informe trimestral</h1><p>Resumen de <strong>ventas</strong> del tercer trimestre.</p><ul><li>Crecimiento del 12 %</li><li>Nuevos clientes: 48</li></ul><table><tr><td>Región</td><td>Ventas</td></tr><tr><td>Norte</td><td>18 400</td></tr></table>' };
        if (/\.xlsx$/i.test(a.ruta))
          return { tipo: 'hoja', lenguaje: 'Excel · 2 hojas', truncado: false, html: '<section class="hoja"><h4>Ventas</h4><div class="tabla-hoja"><table><thead><tr><th></th><th>A</th><th>B</th><th>C</th></tr></thead><tbody><tr><th>1</th><td>Producto</td><td>Unidades</td><td>Precio</td></tr><tr><th>2</th><td>Café</td><td class="num">120</td><td class="num">4.5</td></tr><tr><th>3</th><td>Té</td><td class="num">80</td><td class="num">3.2</td></tr></tbody></table></div></section><section class="hoja"><h4>Notas</h4><p><em>Hoja vacía.</em></p></section>' };
        if (String(a.ruta).endsWith('.md'))
          return { tipo: 'markdown', lenguaje: 'Markdown', truncado: false, html: '<h1>Hialo</h1><p>Explorador de archivos <strong>rápido</strong> hecho en Rust.</p><ul><li>Búsqueda instantánea</li><li>Vista previa</li></ul><pre><code>cargo run</code></pre>' };
        if (/\.(rs|ts|json|toml)$/.test(a.ruta))
          return { tipo: 'codigo', lenguaje: 'Rust', truncado: false, html: '<span class="s-source s-rust"><span class="s-storage s-type">fn</span> <span class="s-entity s-name s-function">main</span>() {\n    <span class="s-support s-macro">println!</span>(<span class="s-string">"hola"</span>); <span class="s-comment">// saludo</span>\n}\n</span>' };
        return { tipo: 'texto', lenguaje: null, truncado: false, html: 'Notas de ejemplo\n- Comprar café\n- Terminar Hialo ✨' };
      }
      case 'analizar_uso': {
        const n = nodo(a.ruta);
        if (!n?.dir) throw new Error('No es una carpeta');
        const total = tamanoRec(n);
        for (let i = 1; i <= 4; i++) {
          await new Promise((r) => setTimeout(r, 120));
          a.avance?.({ bytes: (total * i) / 4, archivos: 600 * i });
        }
        this.usoRaiz = a.ruta;
        return vistaUso(a.ruta, partes(a.ruta).pop() ?? 'C:', n, 2);
      }
      case 'vista_uso': { const n = nodo(a.ruta); if (!n) throw new Error('La carpeta no está en el análisis'); return vistaUso(a.ruta, partes(a.ruta).pop() ?? 'C:', n, 2); }
      case 'quitar_de_uso': case 'cancelar_uso': return;
      case 'marcas': return [...this.marcasSim.values()].map(({ rutas, ...m }) => ({ ...m, cuenta: rutas.size })).sort((x, y) => x.clase.localeCompare(y.clase) || x.nombre.localeCompare(y.nombre));
      case 'crear_marca': {
        if ([...this.marcasSim.values()].some((m) => m.nombre === a.nombre && m.clase === a.clase)) throw 'Ya existe un elemento con ese nombre';
        const id = this.sigMarca++;
        this.marcasSim.set(id, { id, nombre: a.nombre, color: a.color, clase: a.clase, rutas: new Set() });
        return id;
      }
      case 'editar_marca': { const m = this.marcasSim.get(a.id); if (m) Object.assign(m, { nombre: a.nombre, color: a.color }); return; }
      case 'borrar_marca': this.marcasSim.delete(a.id); return;
      case 'marcar': { const m = this.marcasSim.get(a.marca); for (const r of a.rutas) a.poner ? m?.rutas.add(r) : m?.rutas.delete(r); return; }
      case 'rutas_marca': return [...(this.marcasSim.get(a.marca)?.rutas ?? [])];
      case 'marcas_en': return this.mapaMarcas((r) => r.slice(0, r.lastIndexOf(S)) === a.carpeta);
      case 'marcas_de': { const set = new Set(a.rutas); return this.mapaMarcas((r) => set.has(r)); }
      case 'espacios': return [...this.espaciosSim.values()].sort((x, y) => y.actualizado - x.actualizado);
      case 'guardar_espacio': this.espaciosSim.set(a.nombre, { nombre: a.nombre, datos: a.datos, actualizado: Date.now() }); return;
      case 'borrar_espacio': this.espaciosSim.delete(a.nombre); return;
      case 'reglas': return [...this.reglasSim.values()];
      case 'guardar_regla': this.reglasSim.set(a.regla.id, a.regla); return;
      case 'borrar_regla': this.reglasSim.delete(a.id); return;
      case 'simular_regla': {
        const n = nodo(a.regla.carpeta);
        if (!n?.dir) throw `La carpeta «${a.regla.carpeta}» no existe`;
        const exts: string[] = a.regla.condiciones.flatMap((c: { tipo: string; lista?: string[] }) => (c.tipo === 'extension' ? c.lista ?? [] : []));
        return [...n.hijos!].filter(([k, h]) => !h.dir && (!exts.length || exts.includes(k.split('.').pop()!.toLowerCase())))
          .map(([k, h]) => ({ ruta: unir(a.regla.carpeta, k), nombre: k, tamano: h.tamano, destino: a.regla.accion.destino ? unir(a.regla.accion.destino, k) : null, omitido: null }));
      }
      case 'aplicar_regla': return 0;
      case 'buscar_duplicados': {
        for (let f = 0; f < 3; f++) { await new Promise((r) => setTimeout(r, 100)); a.avance?.({ fase: f, hechos: 10, total: 20 }); }
        return [
          { tamano: 2.2e6, hash: 'a1', copias: [{ ruta: 'C:\\Usuarios\\usuario\\Descargas\\montaña.jpg', modificado: ahora - 12 * dia }, { ruta: 'C:\\Usuarios\\usuario\\Imágenes\\montaña (1).jpg', modificado: ahora - 3 * dia }] },
          { tamano: 1200, hash: 'b2', copias: [{ ruta: 'C:\\Usuarios\\usuario\\Descargas\\notas.txt', modificado: ahora - dia }, { ruta: 'C:\\Usuarios\\usuario\\Escritorio\\notas.txt', modificado: ahora - 5 * dia }, { ruta: 'C:\\Usuarios\\usuario\\Documentos\\notas.txt', modificado: ahora - 9 * dia }] },
        ];
      }
      case 'cancelar_duplicados': return;
      case 'eliminar_duplicados': return 1;
      case 'proponer_renombrado': {
        const p = a.patron;
        return (a.rutas as string[]).map((r, i) => {
          const actual = partes(r).pop() ?? r, k = actual.lastIndexOf('.');
          let base = k > 0 ? actual.slice(0, k) : actual; const ext = k > 0 ? actual.slice(k + 1) : '';
          if (p.buscar) base = base.split(p.buscar).join(p.reemplazar);
          let nuevo = p.plantilla.replace('{nombre}', base).replace('{n}', String(p.inicio + i * p.paso).padStart(p.digitos, '0')).replace('{ext}', ext);
          if (p.caso === 'mayusculas') nuevo = nuevo.toUpperCase(); else if (p.caso === 'minusculas') nuevo = nuevo.toLowerCase();
          if (ext) nuevo += '.' + ext;
          return { ruta: r, actual, nuevo, error: /[\\/:*?"<>|]/.test(nuevo) ? 'Nombre no válido' : null };
        });
      }
      case 'aplicar_renombrado': {
        const props = (await this.invocar('proponer_renombrado', a)) as { ruta: string; nuevo: string; actual: string }[];
        for (const x of props) { const padre = nodo(x.ruta.slice(0, x.ruta.lastIndexOf(S)))!; const n = padre.hijos!.get(x.actual)!; padre.hijos!.delete(x.actual); padre.hijos!.set(x.nuevo, n); }
        return props.filter((x) => x.nuevo !== x.actual).length;
      }
      // Herramientas para desarrolladores: «Proyectos\hialo» hace de repositorio Git.
      case 'estado_git': {
        const raizGit = 'C:\\Usuarios\\usuario\\Descargas\\Proyectos\\hialo';
        if (!(a.carpeta + S).startsWith(raizGit + S)) return null;
        const cambios: Record<string, string> = a.carpeta === raizGit ? { 'main.rs': 'modificado', src: 'sin_seguimiento', target: 'ignorado' } : a.carpeta.endsWith('src') ? { 'lib.rs': 'nuevo' } : {};
        return { raiz: raizGit, rama: 'main', separado: false, adelante: 2, atras: 0, cambios, total: Object.values(cambios).filter((c) => c !== 'ignorado').length };
      }
      case 'diff_git':
        return { texto: 'diff --git a/main.rs b/main.rs\n--- a/main.rs\n+++ b/main.rs\n@@ -1,3 +1,3 @@\n fn main() {\n-    println!("hola");\n+    println!("hola, <Hialo>");\n }\n', agregadas: 1, quitadas: 1, binario: false, truncado: false };
      case 'proyecto_en': case 'buscar_proyectos': {
        const base = 'C:\\Usuarios\\usuario\\Descargas\\Proyectos';
        const todos = [
          { ruta: base + '\\hialo', nombre: 'hialo', tipos: ['rust'], modificado: ahora - 2 * dia, limpiables: nodo(base + '\\hialo\\target') ? [{ ruta: base + '\\hialo\\target', nombre: 'target', tamano: 3.1e8, recomendado: true }] : [] },
          { ruta: base + '\\web', nombre: 'web', tipos: ['node'], modificado: ahora - 120 * dia, limpiables: nodo(base + '\\web\\node_modules') ? [{ ruta: base + '\\web\\node_modules', nombre: 'node_modules', tamano: 1.8e8, recomendado: true }] : [] },
        ].filter((p) => p.limpiables.length);
        if (cmd === 'proyecto_en') return todos.find((p) => p.ruta === a.carpeta) ?? null;
        a.avance?.({ carpetas: 12, proyectos: todos.length });
        return todos.filter((p) => (p.ruta + S).startsWith(a.raiz + S));
      }
      case 'cancelar_proyectos': return;
      case 'limpiar_proyectos': return this.invocar('eliminar', { rutas: a.rutas });
      case 'editores': return [
        { programa: 'code', nombre: 'Visual Studio Code', ruta: 'C:\\Usuarios\\usuario\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe' },
        { programa: 'antigravity-ide', nombre: 'Antigravity IDE', ruta: 'C:\\Usuarios\\usuario\\AppData\\Local\\Programs\\Antigravity IDE\\Antigravity IDE.exe' },
        { programa: 'cursor', nombre: 'Cursor', ruta: 'C:\\Usuarios\\usuario\\AppData\\Local\\Programs\\cursor\\Cursor.exe' },
        { programa: 'notepad', nombre: 'Bloc de notas', ruta: 'C:\\Windows\\notepad.exe' },
      ];
      case 'abrir_en_editor': this.ultimoEditor = a.rutas; return this.config.herramientas.editor === 'antigravity-ide' ? 'Antigravity IDE' : 'Visual Studio Code';
      // Menú de Windows: en el navegador solo se simula.
      case 'propiedades': case 'accion_shell': case 'fondo_escritorio': case 'ejecutar_opcion_windows': return;
      case 'crear_acceso_directo': return `${a.ruta} - Acceso directo.lnk`;
      case 'opciones_windows':
        await new Promise((r) => setTimeout(r, 400));
        return ['Editar en el Bloc de notas', 'Cambiar nombre con PowerRename', 'Agregar a Favoritos', 'Compartir', 'Restaurar versiones anteriores', 'Enviar a'].map((t) => ({ nombre: t, texto: t }));
      case 'buscar_actualizacion': return {
        actual: __VERSION__, version: '0.6.0', disponible: true, pagina: 'https://github.com/kevinJ1910/hialo/releases/tag/v0.6.0',
        fecha: new Date().toISOString(), tamano: 11_600_000,
        notas: '## Novedades\n- **Actualizaciones** desde la propia app\n- Antigravity IDE en «Abrir en mi editor»\n\n## Correcciones\n- «Abrir en mi editor» encuentra los editores aunque no estén en el PATH',
      };
      case 'instalar_actualizacion': {
        const avisar = a.progreso as (p: { hechos: number; total: number }) => void, total = 11_600_000;
        for (let i = 1; i <= 10; i++) { await new Promise((r) => setTimeout(r, 120)); avisar({ hechos: (total * i) / 10, total }); }
        return;
      }
      case 'abrir_terminal': {
        // Terminal de eco: repite lo que se escribe.
        const id = ++this.sigTerminal;
        this.terminales.set(id, { salida: a.salida, carpeta: a.carpeta });
        setTimeout(() => this.ecoTerminal(id, `Terminal simulada en ${a.carpeta}\r\n> `), 10);
        return { id, interprete: 'pwsh', windows: 26100 };
      }
      case 'escribir_terminal': this.ecoTerminal(a.id, String(a.datos).replace(/\r/g, '\r\n> ')); return;
      case 'terminal_ir': { const t = this.terminales.get(a.id); if (t) (t.carpeta = a.carpeta), this.ecoTerminal(a.id, `Set-Location '${a.carpeta}'\r\n> `); return 'hecho'; }
      case 'redimensionar_terminal': return;
      case 'cerrar_terminal': this.terminales.delete(a.id); return;
      case 'carpetas_versionadas':
        return [...this.versionadas].map(([ruta, c]) => {
          const vs = this.versionesSim.filter((v) => v.ruta.startsWith(ruta + S));
          return { ruta, ...c, versiones: vs.length, archivos: new Set(vs.map((v) => v.ruta)).size, bytes: vs.reduce((t, v) => t + v.tamano, 0) };
        });
      case 'activar_versiones': {
        this.versionadas.set(a.carpeta, { dias: a.dias, max_bytes: a.maxMb * 1e6 });
        const d = nodo(a.carpeta);
        let n = 0;
        for (const [nombre, h] of d?.hijos ?? []) {
          if (h.dir) continue;
          const ruta = unir(a.carpeta, nombre);
          this.versionesSim.push({ id: this.sigVersion++, ruta, tamano: h.tamano, modificado: h.mod, guardado: ahora - 3 * dia, texto: 'Notas de ejemplo\n- Comprar té\n- Terminar Hialo' });
          this.versionesSim.push({ id: this.sigVersion++, ruta, tamano: h.tamano, modificado: h.mod, guardado: ahora - dia, texto: 'Notas de ejemplo\n- Comprar café\n- Terminar Hialo' });
          n++;
          a.avance?.({ archivos: n, guardados: n });
        }
        this.versionesSim.push({ id: this.sigVersion++, ruta: unir(a.carpeta, 'borrado.txt'), tamano: 120, modificado: ahora - 9 * dia, guardado: ahora - 9 * dia, texto: 'Un archivo que ya no existe' });
        return;
      }
      case 'desactivar_versiones':
        this.versionadas.delete(a.carpeta);
        if (a.borrar) this.versionesSim = this.versionesSim.filter((v) => !v.ruta.startsWith(a.carpeta + S));
        return;
      case 'versiones_de': return this.versionesSim.filter((v) => v.ruta === a.ruta).sort((x, y) => y.guardado - x.guardado).map(({ texto: _t, ...v }) => v);
      case 'versiones_eliminadas': {
        const ult = new Map<string, (typeof this.versionesSim)[number]>();
        for (const v of this.versionesSim) if (v.ruta.startsWith(a.carpeta + S) && !nodo(v.ruta)) ult.set(v.ruta, v);
        return [...ult.values()].map(({ texto: _t, ...v }) => v);
      }
      case 'texto_version': return { texto: this.versionesSim.find((v) => v.id === a.id)?.texto ?? '', binario: false, truncado: false };
      case 'restaurar_version': {
        const v = this.versionesSim.find((x) => x.id === a.id);
        if (!v) throw 'Versión no encontrada';
        const p = partes(v.ruta), nombre = p.pop()!, padre = 'C:\\' + p.join(S);
        const destino = a.comoCopia ? nombre.replace(/(\.[^.]*)?$/, ' (versión)$1') : nombre;
        nodo(padre)?.hijos?.set(destino, archivo(v.tamano, 0));
        return unir(padre, destino);
      }
      case 'es_boveda': return a.ruta.toLowerCase().endsWith('.boveda');
      case 'boveda_abierta': return !!this.bovedasSim.get(a.ruta)?.abierta;
      case 'crear_boveda': {
        if (String(a.contrasena).length < 8) throw 'La contraseña debe tener al menos 8 caracteres';
        const nombre = `${a.nombre}.boveda`, ruta = unir(a.carpeta, nombre);
        nodo(a.carpeta)?.hijos?.set(nombre, carpeta({ 'boveda.hialo': archivo(338, 0), 'indice.bin': archivo(42, 0) }));
        this.bovedasSim.set(ruta, { contrasena: a.contrasena, abierta: true, elementos: [] });
        return ruta;
      }
      case 'abrir_boveda': {
        const b = this.bovedasSim.get(a.ruta) ?? { contrasena: 'contraseña', abierta: false, elementos: [] };
        this.bovedasSim.set(a.ruta, b);
        if (a.contrasena !== b.contrasena) throw 'Contraseña incorrecta';
        b.abierta = true;
        return this.contenidoBoveda(a.ruta);
      }
      case 'cerrar_boveda': { const b = this.bovedasSim.get(a.ruta); if (b) b.abierta = false; return; }
      case 'contenido_boveda': return this.contenidoBoveda(a.ruta);
      case 'agregar_a_boveda': {
        const b = this.bovedasSim.get(a.ruta)!;
        (a.rutas as string[]).forEach((r, i) => {
          const n = nodo(r);
          b.elementos.push({ id: `${Date.now()}-${i}`, ruta: partes(r).pop()!, tamano: n?.tamano ?? 0, modificado: n?.mod ?? ahora, agregado: Date.now(), eliminado: null });
          a.avance?.({ hechos: i + 1, total: a.rutas.length, actual: r });
        });
        if (a.quitarOriginales) void this.invocar('eliminar', { rutas: a.rutas });
        return this.contenidoBoveda(a.ruta);
      }
      case 'extraer_de_boveda': {
        const b = this.bovedasSim.get(a.ruta)!;
        return (a.ids as string[]).map((id) => {
          const e = b.elementos.find((x) => x.id === id)!;
          nodo(a.destino)?.hijos?.set(e.ruta, archivo(e.tamano, 0));
          return unir(a.destino, e.ruta);
        });
      }
      case 'quitar_de_boveda': case 'recuperar_en_boveda': {
        for (const e of this.bovedasSim.get(a.ruta)!.elementos) if (a.ids.includes(e.id)) e.eliminado = cmd === 'quitar_de_boveda' ? Date.now() : null;
        return this.contenidoBoveda(a.ruta);
      }
      case 'vaciar_papelera_boveda': {
        const b = this.bovedasSim.get(a.ruta)!;
        b.elementos = b.elementos.filter((e) => e.eliminado == null);
        return this.contenidoBoveda(a.ruta);
      }
      case 'cambiar_contrasena_boveda': {
        const b = this.bovedasSim.get(a.ruta)!;
        if (a.actual !== b.contrasena) throw 'Contraseña incorrecta';
        b.contrasena = a.nueva;
        return;
      }
      case 'sincronizaciones': return [...this.perfilesSync.values()];
      case 'guardar_sincronizacion': this.perfilesSync.set(a.perfil.id, a.perfil); return;
      case 'borrar_sincronizacion': this.perfilesSync.delete(a.id); return;
      case 'planificar_sincronizacion': {
        const copias = [...(nodo(a.perfil.origen)?.hijos ?? [])].filter(([, h]) => !h.dir).map(([n, h], i) => ({ ruta: n, tamano: h.tamano, motivo: i % 2 ? 'modificado' : 'nuevo' }));
        return { copias, sobrantes: a.perfil.sobrantes ? ['viejo.txt'] : [], bytes: copias.reduce((t, c) => t + c.tamano, 0), iguales: 3 };
      }
      case 'ejecutar_sincronizacion': {
        const n = (a.elegidas as string[]).length;
        for (let i = 0; i < n; i++) a.avance?.({ hechos: i + 1, total: n, actual: a.elegidas[i] });
        return { copiados: n, respaldados: 0, bytes: 1000 * n, respaldo: null };
      }
      case 'plugins': return this.pluginsSim;
      case 'revisar_plugin': return {
        id: 'palabras', nombre: 'Palabras y nombres', version: '1.0.0', descripcion: 'Cuenta palabras y propone nombres limpios.', autor: 'Hialo (ejemplo)',
        permisos: ['leer_contenido', 'renombrar'],
        acciones: [{ id: 'contar', nombre: 'Contar palabras', extensiones: ['txt', 'md'], carpetas: false }, { id: 'limpiar-nombres', nombre: 'Nombres en minúsculas y sin espacios', extensiones: [], carpetas: true }],
      };
      case 'instalar_plugin': {
        const m = (await this.invocar('revisar_plugin', a)) as { id: string };
        this.pluginsSim = [...this.pluginsSim.filter((p) => p.id !== m.id), { ...m, activo: true }];
        return this.pluginsSim;
      }
      case 'activar_plugin': this.pluginsSim = this.pluginsSim.map((p) => (p.id === a.id ? { ...p, activo: a.activo } : p)); return this.pluginsSim;
      case 'desinstalar_plugin': this.pluginsSim = this.pluginsSim.filter((p) => p.id !== a.id); return this.pluginsSim;
      case 'ejecutar_plugin': {
        const nombres = (a.rutas as string[]).map((r) => partes(r).pop()!);
        if (a.accion === 'contar') return { mensaje: null, texto: { titulo: 'Palabras', contenido: nombres.map((n) => `     12 palabras  ${n}`).join('\n') }, propuestas: [] };
        return { mensaje: null, texto: null, propuestas: (a.rutas as string[]).map((r, i) => ({ ruta: r, actual: nombres[i], nuevo: nombres[i].toLowerCase().replace(/\s+/g, '-'), error: null })) };
      }
      case 'aplicar_nombres': {
        for (const [r, n] of a.pares as [string, string][]) await this.invocar('renombrar', { ruta: r, nuevo: n });
        return (a.pares as unknown[]).length;
      }
      case 'ia_estado': return { ...this.iaSim };
      case 'ia_guardar_clave': {
        if (!String(a.clave).trim().startsWith('sk-ant-')) throw 'Las claves de API de Anthropic empiezan por «sk-ant-».';
        this.iaSim.tiene_clave = true;
        return { ...this.iaSim };
      }
      case 'ia_borrar_clave': this.iaSim.tiene_clave = false; return { ...this.iaSim };
      case 'ia_probar_clave': if (!this.iaSim.tiene_clave) throw 'No hay clave de API guardada. Añádela en Ajustes › IA.'; return;
      case 'ia_configurar': this.iaSim.activada = a.activada; this.iaSim.limite_mensual_usd = a.limiteMensualUsd; return { ...this.iaSim };
      case 'ia_autorizar': {
        if (!nodo(a.carpeta)?.dir) throw `No es una carpeta: ${a.carpeta}`;
        if (!this.iaSim.carpetas.includes(a.carpeta)) this.iaSim.carpetas = [...this.iaSim.carpetas, a.carpeta].sort();
        return { ...this.iaSim };
      }
      case 'ia_revocar': this.iaSim.carpetas = this.iaSim.carpetas.filter((c) => c !== a.carpeta); return { ...this.iaSim };
      case 'ia_preparar': {
        const t = a.tarea;
        const ruta: string = t.carpeta ?? t.archivo ?? t.rutas[0];
        if (!this.iaSim.activada) throw 'La IA está apagada. Actívala en Ajustes › IA.';
        if (!this.iaSim.carpetas.some((c) => ruta === c || ruta.startsWith(c + S))) throw `La carpeta no está autorizada para la IA: ${ruta}`;
        const hijos = t.carpeta ? [...(nodo(t.carpeta)?.hijos?.keys() ?? [])] : [];
        const mensaje = t.tipo === 'resumir' ? `Archivo «${partes(t.archivo).pop()}»:\n<contenido>\nNotas de ejemplo\n</contenido>\n\nResume este archivo…`
          : t.tipo === 'nombres' ? `Nombres actuales:\n<nombres>\n${t.rutas.map((r: string) => partes(r).pop()).join('\n')}\n</nombres>`
          : `Carpeta «${partes(t.carpeta).pop()}». Listado:\n<listado>\n${hijos.join('\n')}\n</listado>\n\n${t.pregunta ?? t.instruccion}`;
        const id = this.sigEnvioIa++;
        const envio = { id, tipo: t.tipo, titulo: t.tipo, sistema: 'Eres el asistente integrado en Hialo…', mensaje, modelo: 'claude-opus-5-5', caracteres: mensaje.length + 400, tokens_estimados: Math.ceil(mensaje.length / 3) + 200, coste_maximo: 0.25, incluye_contenido: t.tipo === 'resumir', omitidos: 0, gastado_mes_usd: this.iaSim.gastado_mes_usd, limite_mensual_usd: this.iaSim.limite_mensual_usd };
        if (this.iaSim.gastado_mes_usd + envio.coste_maximo > this.iaSim.limite_mensual_usd) throw 'Este envío superaría el límite de gasto del mes.';
        this.enviosIa.set(id, { envio, tarea: t, hijos });
        return envio;
      }
      case 'ia_descartar': this.enviosIa.delete(a.id); return;
      case 'ia_enviar': {
        const e = this.enviosIa.get(a.id);
        if (!e) throw 'Este envío ya no está disponible; vuelve a prepararlo';
        this.enviosIa.delete(a.id);
        if (!this.iaSim.tiene_clave) throw 'No hay clave de API guardada. Añádela en Ajustes › IA.';
        await new Promise((r) => setTimeout(r, 300));
        const coste = 0.012;
        this.iaSim.gastado_mes_usd += coste;
        this.iaSim.peticiones_mes++;
        const t = e.tarea;
        const hijos: string[] = e.hijos;
        if (t.tipo === 'resumir') return { tipo: 'resumen', texto: 'Notas personales con una lista de tareas.\n\n- Comprar café\n- Terminar Hialo', coste };
        if (t.tipo === 'nombres') return { tipo: 'nombres', propuestas: t.rutas.map((r: string) => { const n = partes(r).pop()!; return { ruta: r, actual: n, nuevo: '2025-' + n.toLowerCase().replace(/\s+/g, '-'), error: null }; }), coste };
        if (t.tipo === 'preguntar') return { tipo: 'respuesta', texto: `Encontré ${Math.min(2, hijos.length)} elementos que encajan con «${t.pregunta}».`, rutas: hijos.slice(0, 2).map((h) => unir(t.carpeta, h)), coste };
        const archivos = hijos.filter((h) => !nodo(unir(t.carpeta, h))?.dir);
        return {
          tipo: 'plan', resumen: 'Agrupar los archivos sueltos por tipo.', coste,
          movimientos: archivos.slice(0, 4).map((h, i) => ({ origen: unir(t.carpeta, h), destino: unir(t.carpeta, i % 2 ? 'Documentos' : 'Varios'), motivo: i % 2 ? 'Es un documento' : 'Archivo suelto', carpeta_nueva: !nodo(unir(t.carpeta, i % 2 ? 'Documentos' : 'Varios')), error: i === 3 ? 'Ya existe un elemento con ese nombre en el destino' : null })),
        };
      }
      case 'ia_aplicar_plan': {
        const grupos = new Map<string, string[]>();
        for (const m of a.movimientos as { origen: string; destino: string }[]) grupos.set(m.destino, [...(grupos.get(m.destino) ?? []), m.origen]);
        let n = 0;
        for (const [destino, origenes] of grupos) {
          if (!nodo(destino)) await this.invocar('crear_carpeta', { dir: 'C:\\' + partes(destino).slice(0, -1).join(S), nombre: partes(destino).pop() });
          await this.invocar('mover', { origenes, destino });
          n += origenes.length;
        }
        return n;
      }
      case 'leer_config': return structuredClone(this.config);
      case 'guardar_config': this.config = structuredClone(a.config); return;
      case 'leer_texto': return 'Notas de ejemplo\n- Comprar café\n- Terminar Hialo ✨';
      case 'abrir': case 'nueva_ventana': case 'vigilar': return;
      case 'copiar': case 'mover': {
        const origenes = a.origenes as string[];
        const padres = origenes.map((r) => 'C:\\' + partes(r).slice(0, -1).join(S));
        return this.tarea(cmd, origenes.length, [a.destino, ...padres], () =>
          this.anotar(`${cmd} ${origenes.length === 1 ? '1 elemento' : origenes.length + ' elementos'}`, [a.destino, ...padres], () => this.copiarOMover(cmd, a)));
      }
      case 'deshacer': case 'rehacer': {
        const de = cmd === 'deshacer' ? this.hecho : this.deshecho, a_ = cmd === 'deshacer' ? this.deshecho : this.hecho;
        const op = de.pop();
        if (!op) throw `No hay nada que ${cmd}`;
        a_.push(op);
        raiz.hijos = structuredClone(cmd === 'deshacer' ? op.antes : op.despues);
        this.tamanos.clear();
        return { descripcion: op.desc, carpetas: op.carpetas };
      }
      case 'historial': return { deshacer: this.hecho.at(-1)?.desc ?? null, rehacer: this.deshecho.at(-1)?.desc ?? null };
      case 'buscar_indice': {
        const q = String(a.texto).toLowerCase(), res: unknown[] = [];
        const rec = (ruta: string, n: Nodo) =>
          n.hijos?.forEach((h, k) => {
            const r = unir(ruta, k), pos = k.toLowerCase().indexOf(q);
            if (pos >= 0 && res.length < a.limite) res.push({ ruta: r, nombre: k, carpeta: ruta, es_dir: h.dir, tamano: h.tamano, modificado: h.mod, puntos: 100, posiciones: [...q].map((_, i) => pos + i) });
            rec(r, h);
          });
        rec('C:', raiz);
        return res;
      }
      case 'estado_indice': return { elementos: 2100, escaneando: false, contenido: 12, indexando_contenido: false, raices: ['C:\\Usuarios\\usuario'] };
      case 'pausar_tarea': case 'reanudar_tarea': case 'cancelar_tarea': return;
      case 'renombrar': {
        const p = partes(a.ruta), nombre = p.pop()!, padre = nodo('C:\\' + p.join(S))!;
        if (padre.hijos!.has(a.nuevo)) throw 'Ya existe un elemento con ese nombre';
        this.anotar(`renombrar a «${a.nuevo}»`, ['C:\\' + p.join(S)], () => { padre.hijos!.set(a.nuevo, padre.hijos!.get(nombre)!); padre.hijos!.delete(nombre); });
        return unir('C:\\' + p.join(S), a.nuevo);
      }
      case 'crear_carpeta': {
        const d = nodo(a.dir)!;
        if (d.hijos!.has(a.nombre)) throw 'Ya existe un elemento con ese nombre';
        this.anotar('crear carpeta', [a.dir], () => d.hijos!.set(a.nombre, carpeta({})));
        return unir(a.dir, a.nombre);
      }
      case 'comprimir': {
        const rutas = a.rutas as string[];
        const p = partes(rutas[0]), dir = 'C:\\' + p.slice(0, -1).join(S), d = nodo(dir)!;
        const primero = p.at(-1)!, n0 = d.hijos!.get(primero);
        const base = rutas.length > 1 ? p.at(-2) ?? 'Archivos' : n0?.dir ? primero : primero.replace(/\.[^.]*$/, '');
        let nombre = `${base}.zip`;
        for (let i = 2; d.hijos!.has(nombre); i++) nombre = `${base} (${i}).zip`;
        const medir = (n?: Nodo): number => (!n ? 0 : n.dir ? [...n.hijos!.values()].reduce((s, h) => s + medir(h), 0) : n.tamano);
        const tam = rutas.reduce((s, r) => s + medir(nodo(r)), 0);
        const zip = unir(dir, nombre);
        const id = this.tarea('comprimir', rutas.length, [dir], () =>
          this.anotar(`comprimir «${nombre}»`, [dir], () => d.hijos!.set(nombre, archivo(Math.round(tam * 0.62), 0))));
        return [id, zip];
      }
      case 'extraer': {
        const ids: number[] = [];
        for (const r of a.rutas as string[]) {
          if (!/\.zip$/i.test(r)) throw `«${r.split(S).pop()}» no es un archivo .zip`;
          const p = partes(r), dir = 'C:\\' + p.slice(0, -1).join(S), d = nodo(dir)!;
          const base = p.at(-1)!.replace(/\.zip$/i, '');
          let nombre = base;
          for (let i = 2; d.hijos!.has(nombre); i++) nombre = `${base} (${i})`;
          ids.push(this.tarea('extraer', 1, [dir], () =>
            this.anotar(`extraer «${nombre}»`, [dir], () =>
              d.hijos!.set(nombre, carpeta({ 'leeme.txt': archivo(1200, 0), 'datos.csv': archivo(48_000, 0), imagenes: carpeta({ 'portada.png': archivo(380_000, 0) }) })))));
        }
        return ids;
      }
      case 'eliminar': {
        const rutas = a.rutas as string[];
        const padres = rutas.map((r) => 'C:\\' + partes(r).slice(0, -1).join(S));
        return this.tarea('eliminar', rutas.length, padres, () =>
          this.anotar(`eliminar ${rutas.length === 1 ? '1 elemento' : rutas.length + ' elementos'}`, padres, () => {
            for (const r of rutas) { const p = partes(r), n = p.pop()!; nodo('C:\\' + p.join(S))?.hijos?.delete(n); }
          }));
      }
    }
    throw `Comando simulado desconocido: ${cmd}`;
  }
}

export const simulacion = new Simulacion();
