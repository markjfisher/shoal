// Explanatory speech timing only. Never used to choose an oracle offset.
#include <stdio.h>
#include <math.h>
static float x[131072],y[131072];
int main(void) {
  if (fread(x,4,131072,stdin)!=131072 || fread(y,4,131072,stdin)!=131072) return 1;
  double best = -1; unsigned lag=0;
  for (unsigned i=0;i<8192;i++){
    double xy=0, xx=0, yy=0;
    for(unsigned j=0;j<122880;j++){
      xy+=x[j]*y[j+i];xx+=x[j]*x[j];yy+=y[j+i]*y[j+i];
    }
    double r=xy/sqrt(xx*yy);
    if(r>best){lag=i;best=r;}
  }
  printf("Speech peak correlation %.6f at %u samples %.3f ms\n",best,lag,lag/48.);
}
