// Tipos que reflejan las estructuras serializadas por el núcleo en Rust (crates/core y crates/app).

export type Tipo = 'carpeta' | 'imagen' | 'video' | 'audio' | 'documento' | 'comprimido' | 'codigo' | 'ejecutable' | 'otro';

export interface Entrada {
  nombre: string;
  ruta: string;
  es_dir: boolean;
  /** Bytes. `null` en carpetas cuyo tamaño aún no se calculó. */
  tamano: number | null;
  modificado: number;
  extension: string;
  tipo: Tipo;
  oculto: boolean;
  /** En resultados de búsqueda: posiciones del nombre que coinciden. */
  coincide?: number[];
  /** En búsquedas por contenido: texto donde aparece, con rangos (en caracteres) resaltados. */
  fragmento?: { texto: string; resaltado: [number, number][] };
}

export type Orden = 'nombre' | 'modificado' | 'tamano' | 'tipo' | 'relevancia';

export interface Filtro {
  tipos: Tipo[];
  tam_min: number | null;
  tam_max: number | null;
  desde: number | null;
  hasta: number | null;
  texto: string;
  /** Extensiones admitidas (sin punto). */
  extensiones: string[];
  /** La carpeta contenedora incluye este texto. */
  carpeta: string;
}

export type Origen = { tipo: 'carpeta'; ruta: string } | { tipo: 'busqueda'; canal: string } | { tipo: 'rutas'; rutas: string[] };

export interface Consulta {
  origen: Origen;
  orden: Orden;
  asc: boolean;
  ocultos: boolean;
  filtro: Filtro;
  forzar: boolean;
}

export interface Listado {
  entradas: Entrada[];
  total: number;
  /** Adelanto de una carpeta grande que se sigue leyendo. */
  parcial: boolean;
}

export interface Unidad {
  nombre: string;
  punto_montaje: string;
  total: number;
  libre: number;
}

export interface Acceso {
  nombre: string;
  ruta: string;
  icono: string;
}

export interface TamanoCarpeta {
  canal: string;
  ruta: string;
  tamano: number;
}

export interface ProgresoBusqueda {
  canal: string;
  encontrados: number;
  fin: boolean;
}

export type Vista = 'lista' | 'cuadricula' | 'galeria';

/** Estado propio de cada pestaña. */
export interface Pestana {
  id: string;
  ruta: string;
  hist: string[];
  idx: number;
  orden: Orden;
  asc: boolean;
  filtro: Filtro;
  vista: Vista;
  /** Buscar también dentro del contenido de los archivos. */
  enContenido?: boolean;
  /** Orden elegido durante una búsqueda (`null` = relevancia). */
  ordenBusqueda?: Orden | null;
  /** Agrupar por tipo, fecha o tamaño. */
  agrupar: 'nada' | 'tipo' | 'fecha' | 'tamano';
  /** Texto de la búsqueda recursiva en curso, o `null` si se muestra la carpeta. */
  busqueda: string | null;
  scroll: number;
  sel: Set<string>;
  ancla: string | null;
}

export const filtroVacio = (): Filtro => ({ tipos: [], tam_min: null, tam_max: null, desde: null, hasta: null, texto: '', extensiones: [], carpeta: '' });

export type Fase = 'en_curso' | 'pausada' | 'terminada' | 'cancelada' | 'fallida';

export interface Avance {
  hechos: number;
  total: number;
  actual: string;
}

/** Estado de una operación en segundo plano (evento `tarea`). */
export interface EstadoTarea {
  id: number;
  tipo: 'copiar' | 'mover' | 'eliminar' | 'comprimir' | 'extraer';
  fase: Fase;
  avance: Avance;
  elementos: number;
  error: string | null;
  /** Carpetas que cambiaron (solo al terminar). */
  carpetas: string[];
}

/** Qué se puede deshacer y rehacer. */
export interface Historial {
  deshacer: string | null;
  rehacer: string | null;
}

export interface Deshecho {
  descripcion: string;
  carpetas: string[];
}

/** Resultado del índice de nombres (paleta de comandos). */
export interface Hallazgo {
  ruta: string;
  nombre: string;
  carpeta: string;
  es_dir: boolean;
  tamano: number;
  modificado: number;
  puntos: number;
  posiciones: number[];
}

export interface EstadoIndice {
  elementos: number;
  escaneando: boolean;
  contenido: number;
  indexando_contenido: boolean;
  raices: string[];
}

/** Vista previa de un documento generada en Rust (HTML ya saneado). */
export interface Previa {
  tipo: 'markdown' | 'codigo' | 'texto' | 'word' | 'hoja';
  html: string;
  lenguaje: string | null;
  truncado: boolean;
}

/** Nodo del mapa de uso de disco (ya podado por Rust). */
export interface VistaUso {
  nombre: string;
  ruta: string;
  tamano: number;
  archivos: number;
  es_dir: boolean;
  /** «Otros (n)»: suma de elementos pequeños; no se puede abrir. */
  agrupado: boolean;
  hijos: VistaUso[];
}
export interface AvanceUso {
  bytes: number;
  archivos: number;
}

// ------------------------------------------------------------- organización (fase 4)
export type ClaseMarca = 'etiqueta' | 'coleccion';
export interface Marca {
  id: number;
  nombre: string;
  color: string;
  clase: ClaseMarca;
  cuenta: number;
}
export interface Espacio {
  nombre: string;
  datos: string;
  actualizado: number;
}
export type Condicion =
  | { tipo: 'extension'; lista: string[] }
  | { tipo: 'nombre_contiene'; texto: string }
  | { tipo: 'tamano_mayor'; bytes: number }
  | { tipo: 'tamano_menor'; bytes: number }
  | { tipo: 'mas_antiguo'; dias: number };
export type AccionRegla = { tipo: 'mover'; destino: string } | { tipo: 'copiar'; destino: string } | { tipo: 'etiquetar'; marca: number } | { tipo: 'papelera' };
export interface Regla {
  id: string;
  nombre: string;
  carpeta: string;
  condiciones: Condicion[];
  accion: AccionRegla;
  automatica: boolean;
}
export interface PasoRegla {
  ruta: string;
  nombre: string;
  tamano: number;
  destino: string | null;
  omitido: string | null;
}
export interface GrupoDuplicados {
  tamano: number;
  hash: string;
  copias: { ruta: string; modificado: number }[];
}
export interface AvanceDuplicados {
  fase: number;
  hechos: number;
  total: number;
}
export interface PatronRenombrado {
  plantilla: string;
  buscar: string;
  reemplazar: string;
  regex: boolean;
  distinguir_mayusculas: boolean;
  caso: 'igual' | 'minusculas' | 'mayusculas' | 'titulo';
  inicio: number;
  paso: number;
  digitos: number;
}
export interface PropuestaNombre {
  ruta: string;
  actual: string;
  nuevo: string;
  error: string | null;
}

// ---------------------------------------------------------------- herramientas para desarrolladores
export type CambioGit = 'ignorado' | 'sin_seguimiento' | 'renombrado' | 'eliminado' | 'nuevo' | 'modificado' | 'conflicto';
export interface EstadoGit {
  raiz: string;
  rama: string;
  separado: boolean;
  adelante: number;
  atras: number;
  cambios: Record<string, CambioGit>;
  total: number;
}
export interface DiffGit { texto: string; agregadas: number; quitadas: number; binario: boolean; truncado: boolean }
export type TipoProyecto = 'node' | 'rust' | 'python' | 'java' | 'dot_net' | 'flutter' | 'go';
export interface Limpiable { ruta: string; nombre: string; tamano: number; recomendado: boolean }
export interface Proyecto { ruta: string; nombre: string; tipos: TipoProyecto[]; limpiables: Limpiable[]; modificado: number }
export interface AvanceProyectos { carpetas: number; proyectos: number }
export interface Editor { programa: string; nombre: string; ruta: string }
export interface Herramientas { editor: string; argumentos: string[]; terminal: string; seguir_carpeta: boolean }
/** Configuración de config.toml (solo lo que usa la interfaz; el resto se conserva tal cual). */
export interface Config { herramientas: Herramientas; [otro: string]: unknown }
/** `windows`: número de compilación de Windows (la terminal corre sobre ConPTY); null en otros sistemas. */
export interface Terminal { id: number; interprete: string; windows: number | null }
export type SeguirTerminal = 'hecho' | 'ocupada' | 'no_citable';

// ---------------------------------------------------------------- fase 6: versiones, bóveda, sincronización
export interface CarpetaVersionada { ruta: string; dias: number; max_bytes: number; versiones: number; archivos: number; bytes: number }
export interface Version { id: number; ruta: string; tamano: number; modificado: number; guardado: number }
export interface TextoVersion { texto: string; binario: boolean; truncado: boolean }
export interface AvanceVersiones { archivos: number; guardados: number }
export interface ElementoBoveda { id: string; ruta: string; tamano: number; modificado: number; agregado: number; eliminado: number | null }
export interface ContenidoBoveda { elementos: ElementoBoveda[]; papelera: ElementoBoveda[] }
export interface Avance { hechos: number; total: number; actual: string }
export interface PerfilSync { id: string; nombre: string; origen: string; destino: string; sobrantes: boolean; excluir: string[] }
export interface CopiaSync { ruta: string; tamano: number; motivo: 'nuevo' | 'modificado' }
export interface PlanSync { copias: CopiaSync[]; sobrantes: string[]; bytes: number; iguales: number }
export interface ResumenSync { copiados: number; respaldados: number; bytes: number; respaldo: string | null }
// Fase 8: plugins WASM.
export type PermisoPlugin = 'leer_contenido' | 'renombrar';
export interface AccionPlugin { id: string; nombre: string; extensiones: string[]; carpetas: boolean }
export interface ManifiestoPlugin { id: string; nombre: string; version: string; descripcion: string; autor: string; permisos: PermisoPlugin[]; acciones: AccionPlugin[] }
export interface InfoPlugin extends ManifiestoPlugin { activo: boolean }
export interface ResultadoPlugin { mensaje: string | null; texto: { titulo: string; contenido: string } | null; propuestas: PropuestaNombre[] }

// Fase 7: IA con Claude.
export interface EstadoIa {
  activada: boolean;
  tiene_clave: boolean;
  carpetas: string[];
  limite_mensual_usd: number;
  gastado_mes_usd: number;
  peticiones_mes: number;
  modelo: string;
}
export type TareaIa =
  | { tipo: 'preguntar'; carpeta: string; pregunta: string }
  | { tipo: 'organizar'; carpeta: string; instruccion: string }
  | { tipo: 'nombres'; rutas: string[]; instruccion: string }
  | { tipo: 'resumir'; archivo: string };
export interface EnvioIa {
  id: number;
  tipo: TareaIa['tipo'];
  titulo: string;
  sistema: string;
  mensaje: string;
  modelo: string;
  caracteres: number;
  tokens_estimados: number;
  coste_maximo: number;
  incluye_contenido: boolean;
  omitidos: number;
  gastado_mes_usd: number;
  limite_mensual_usd: number;
}
export interface MovimientoIa { origen: string; destino: string; motivo: string; carpeta_nueva: boolean; error: string | null }
export type ResultadoIa =
  | { tipo: 'respuesta'; texto: string; rutas: string[]; coste: number }
  | { tipo: 'plan'; resumen: string; movimientos: MovimientoIa[]; coste: number }
  | { tipo: 'nombres'; propuestas: PropuestaNombre[]; coste: number }
  | { tipo: 'resumen'; texto: string; coste: number };

/** Resultado de buscar actualizaciones (ver actualizaciones.rs). */
export interface Actualizacion {
  actual: string;
  version: string;
  disponible: boolean;
  notas: string;
  pagina: string;
  fecha: string | null;
  tamano: number;
}
