// Programme lancé par les loaders de test. Écrit « <programme> <bibliothèque> <arguments> » dans out.txt.
#include <stdio.h>

#ifdef _WIN32
#include <windows.h>
#define EXPORT __declspec(dllexport)
#else
#include <dlfcn.h>
#include <unistd.h>
#define EXPORT
#endif

#ifdef LIBRARY
EXPORT int library_value(void) { return 0x5EAD1234; }
#else
// Appelée dès le début de main() : la modification doit déjà être faite.
static int early;
__attribute__((noinline)) int value(void)
{
    __asm__ volatile("");
    return 0x5EAD4321;
}
int main(int argc, char** argv)
{
    int (*f)(void) = 0;
    early = value();
    if (argc > 1) { // bibliothèque chargée en retard
#ifdef _WIN32
        Sleep(300);
        HMODULE h = LoadLibraryA("late.dll");
        if (h) f = (int (*)(void))(void*)GetProcAddress(h, "library_value");
        Sleep(700);
#else
        usleep(300000);
        void* h = dlopen("./liblate.so", RTLD_NOW);
        if (h) f = (int (*)(void))dlsym(h, "library_value");
        usleep(700000);
#endif
    }
    FILE* o = fopen("out.txt", "w");
    if (!o) return 2;
    fprintf(o, "%X %X", early, f ? f() : 0);
    for (int i = 1; i < argc; ++i) fprintf(o, " [%s]", argv[i]);
    fclose(o);
    return 0;
}
#endif
