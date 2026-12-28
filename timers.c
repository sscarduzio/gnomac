// how late a sleeping program is woken: 1500 sleeps of 7.3 ms
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <sys/prctl.h>
static int c(const void*a,const void*b){double x=*(double*)a-*(double*)b;return x<0?-1:x>0;}
int main(){prctl(PR_SET_TIMERSLACK,1);static double d[1500];struct timespec t,n;clock_gettime(CLOCK_MONOTONIC,&t);
for(int i=0;i<1500;i++){t.tv_nsec+=7300000;if(t.tv_nsec>=1000000000)t.tv_nsec-=1000000000,t.tv_sec++;clock_nanosleep(CLOCK_MONOTONIC,TIMER_ABSTIME,&t,0);clock_gettime(CLOCK_MONOTONIC,&n);d[i]=(n.tv_sec-t.tv_sec)*1e3+(n.tv_nsec-t.tv_nsec)/1e6;}
qsort(d,1500,8,c);printf("late, ms: median %.3f  90%% %.3f  99%% %.3f  worst %.3f\n",d[750],d[1350],d[1485],d[1499]);}
