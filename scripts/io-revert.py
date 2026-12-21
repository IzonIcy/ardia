import sys
p,a,b=sys.argv[1:4]; s=open(p).read(); assert s.count(a)==1,(p,s.count(a),a); open(p,"w").write(s.replace(a,b))
