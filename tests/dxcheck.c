#define COBJMACROS
#include <d3d11.h>
#include <stdio.h>
int main(){
 HWND w=CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW,L"STATIC",L"Pulse HUD DXGI validation",WS_POPUP|WS_VISIBLE,10,10,32,32,NULL,NULL,NULL,NULL);
 DXGI_SWAP_CHAIN_DESC d={0};
 d.BufferDesc.Width=32;d.BufferDesc.Height=32;d.BufferDesc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;d.SampleDesc.Count=1;d.BufferUsage=DXGI_USAGE_RENDER_TARGET_OUTPUT;d.BufferCount=2;d.OutputWindow=w;d.Windowed=TRUE;d.SwapEffect=DXGI_SWAP_EFFECT_FLIP_DISCARD;
 IDXGISwapChain* s; ID3D11Device* dev;ID3D11DeviceContext* ctx;
 if(FAILED(D3D11CreateDeviceAndSwapChain(NULL,D3D_DRIVER_TYPE_HARDWARE,NULL,0,NULL,0,D3D11_SDK_VERSION,&d,&s,&dev,NULL,&ctx)))return 1;
 if(getchar()==EOF)return 2;
 LARGE_INTEGER freq,ts[301];QueryPerformanceFrequency(&freq);
 int ok=0;
 for(int i=0;i<301;i++){
 MSG m;while(PeekMessage(&m,0,0,0,PM_REMOVE)){TranslateMessage(&m);DispatchMessage(&m);}
 QueryPerformanceCounter(&ts[ok]);
 if(IDXGISwapChain_Present(s,0,0)==0)ok++;
 Sleep(i%100==50?45:5);
 }
 printf("%lld\n",freq.QuadPart);
 for(int i=0;i<ok;i++)printf("%lld\n",ts[i].QuadPart);
 return 0;}

