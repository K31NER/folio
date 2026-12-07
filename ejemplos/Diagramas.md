# Diagramas Mermaid

Cualquier bloque de código marcado como `mermaid` se dibuja. Haz clic sobre uno para editar su código.

## Secuencia

```mermaid
sequenceDiagram
    participant U as Usuario
    participant A as Apunte
    participant D as Disco
    U->>A: Escribe en la nota
    A-->>A: Espera 0,7 s sin cambios
    A->>D: Guarda en un archivo temporal
    D-->>A: Listo
    A->>D: Lo cambia por el original
    A-->>U: «Guardado»
```

## Estados

```mermaid
stateDiagram-v2
    [*] --> Leyendo
    Leyendo --> Editando: escribir
    Editando --> Guardando: 0,7 s sin teclear
    Guardando --> Leyendo: guardado
    Editando --> Leyendo: Ctrl + S
```

## Gantt

```mermaid
gantt
    title Proyecto de ejemplo
    dateFormat YYYY-MM-DD
    section Diseño
    Bocetos          :done,    d1, 2026-12-01, 3d
    Revisión         :active,  d2, after d1, 2d
    section Construcción
    Primera versión  :         c1, after d2, 5d
    Pruebas          :         c2, after c1, 3d
```

## Torta

```mermaid
pie title ¿En qué se va el día?
    "Programar" : 45
    "Reuniones" : 20
    "Correos" : 15
    "Café" : 20
```

## Clases

```mermaid
classDiagram
    class Nota {
        +ruta
        +texto
        +guardar()
    }
    class Imagen {
        +nombre
        +bytes
    }
    Nota "1" --> "*" Imagen : contiene
```

Volver a la [bienvenida](Bienvenida.md).
